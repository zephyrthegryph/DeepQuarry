//! Generated native bodies (AOT, `runtime/docs/aot.md`): a DM proc compiled ahead of time to a Rust function that runs the
//! proc's frame, built into the server (crate `game-aot`, written by `aot-gen`), with the interpreter as the reference and the
//! fallback.
//!
//! A generated body is not a replacement of the call: the call pushes the usual frame (`enter`, `push_frame`), and the run loop
//! (`Vm::run_loop`), when the proc on top has a body installed, calls the body instead of stepping the decoded code. The body is
//! a state machine over the proc's resume points (`loop { match pc { .. } }`) that runs the same per-instruction methods `step`
//! dispatches to (`Vm::op_*` in `fastcode.rs`), so an operation's behaviour is written once; anything it has no emitter for is
//! `op_generic` (`exec`). All live state stays where the interpreter keeps it (the frame, the fiber's value stack, the
//! registers), so a call, a sleep, `spawn`, a runtime error, the recursion limit, the stall dump and the reclaim pass work
//! exactly as for an interpreted frame. A body leaves to the run loop on a call (the callee's frame runs, interpreted or
//! native, and the loop re-enters the body at the frame's `pc`), on a return, a trap, a sleep, or when the slice budget runs out.
//!
//! Bodies are matched to procs by their **shape** ([`shape_hash`]): the opcodes, the instruction count and every operand a body
//! bakes in (jump targets, argument counts, local and argument indices, number constants), with the operands that name image ids
//! (strings, procs, types, globals) masked out: a body reads those from the decoded form at run time. An image whose proc
//! changed keeps the old body off that proc (it is interpreted, reported as stale) until the next `aot_build.sh`.
//!
//! Flags: `BWORLD_AOT=0` installs nothing; `BWORLD_AOT=a|b` (proc paths) or `BWORLD_AOT=@file` (one path a line) installs only
//! those; unset, `1` or `all` installs every body whose shape matches. `BVM_PROFILE=1` runs every proc interpreted (the profile
//! counts instructions). `BWORLD_AOT_TRACE=1` prints the install report.

use std::any::Any;
use std::sync::Arc;

use rustydream_image::{Const, Operand, ProcId, ProgramImage, Value as ImgValue, VarRef};

pub use crate::fastcode::{Fast, Flow};
pub use crate::vm::Step;
pub use rustydream_image::Insn;

use crate::host::Host;
use crate::value::Value;
use crate::vm::{Fiber, Vm};

/// A generated body: `(vm, host, fiber, the proc's code, its decoded form, at, left)`. `at` receives the pc of the instruction
/// that left (the run loop reports a trap there); `left` is the run loop's slice budget (the body charges it as the loop would).
pub type NativeBody<H> = fn(&mut Vm, &mut H, &mut Fiber, &[Insn], &[Fast], &mut usize, &mut u64) -> Flow;

/// One generated body, as `game-aot` lists them.
pub struct Entry<H: 'static> {
    /// The proc path it was generated from (the selector, the stale report).
    pub label: &'static str,
    /// [`shape_hash`] of the body it was generated from.
    pub shape: u64,
    /// 0, or the [`program_fingerprint`] its direct field sites were proven on (aot-5): the body installs only on that program.
    pub program: u64,
    /// Its direct field sites' layout, `(class path, variable name, slot, a write)`: the install recomputes each ([`Layout::direct`]) and
    /// leaves the body off when one differs.
    pub fields: &'static [(&'static str, &'static str, u32, bool)],
    pub body: NativeBody<H>,
    /// The body as one Rust fn of its own (the native emitter, aot-10): entered with its frame on top at pc 0.
    pub native: Option<NativeFn<H>>,
    /// Its spawn entries: `(pc, fn)` resumes a spawned copy of the frame at `pc`.
    pub spawns: &'static [(u32, NativeFn<H>)],
}

// ---- The native bodies' runtime (aot-10, `runtime/docs/aot.md` "Native bodies"). ----
//
// The fiber's frames, slots and value stack stay the truth; a native activation is a cache of its frame, written back (pc,
// operand stack) at every call and suspend point, so the interpreter can always finish a frame from its pc. A body returns the
// value its caller receives, or a boxed trap: `Trap::Resume(d)` (settled: the frame at depth `d` goes on at its pc),
// `Trap::Cancel` (the fiber was killed asleep), `Trap::Fatal`, or a raw `Runtime`/`Throw`/`Unimplemented` still to settle.

/// A native body: its frame is on top, pushed by its caller, at pc 0 or a spawn entry's pc. `left` is the slice budget.
pub type NativeFn<H> = fn(&mut Vm, &mut H, &mut Fiber, &mut u64) -> Result<Value, Box<Trap>>;

pub use crate::vm::Trap;

/// Settles `raw`, raised by the instruction at `pc` of the top frame (whose `pc` the body already set past it), as the run
/// loop does: counters, `try` unwinding, the proc aborted with null for its caller. `Resume(depth)` names the frame that goes
/// on; `Unimplemented`, `Resume`, `Cancel` and `Fatal` come back untouched (the run loop reports an unimplemented opcode).
pub fn settle_trap<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, pc: usize, raw: Trap) -> Box<Trap> {
    if !matches!(raw, Trap::Runtime(_) | Trap::Throw(_)) {
        return Box::new(raw);
    }
    let Some(proc) = fib.frames.last().map(|f| f.proc) else { return Box::new(Trap::Resume(0)) };
    let image = vm.image.clone();
    match vm.settle(host, fib, &image, proc, pc, Err(raw)) {
        Ok(_) => Box::new(Trap::Resume(fib.frames.len() as u32)),
        Err(e) => Box::new(Trap::Fatal(Box::new(e))),
    }
}

/// The top frame returns `v`: what [`Vm::do_return`] does, except that the value its caller receives (by the frame's mode:
/// `v`, or `New`'s object) comes back instead of being pushed. A caller whose `src` was deleted meanwhile stops, as DreamDaemon
/// stops it: `Err(Resume(d))`. The last frame returning: `Ok(v)`, the fiber is done.
pub fn ret<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, v: Value) -> Result<Value, Box<Trap>> {
    let gives = match vm.end_frame(host, fib, Some(v)) {
        crate::vm::Ended::Done(v) => return Ok(v),
        crate::vm::Ended::Gives(v) => v.unwrap_or(Value::Null),
    };
    if fib.frames.last().is_some_and(|f| matches!(f.src, Value::Obj(o) if host.is_deleted(o))) {
        return Err(match vm.stop_deleted_frames(host, fib) {
            Ok(_) => Box::new(Trap::Resume(fib.frames.len() as u32)),
            Err(t) => Box::new(t),
        });
    }
    Ok(gives)
}

/// One budget unit at a back edge: the last one suspends the fiber to the scheduler ([`suspend`] with `Outcome::Yield`); it
/// goes on with the budget of the slice that resumes it.
#[inline(always)]
pub fn spend_raw<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, left: &mut u64) -> Result<(), Box<Trap>> {
    if *left == 0 {
        suspend(vm, host, fib, crate::vm::Outcome::Yield)?;
        *left = vm.aot.wake_budget;
        return Ok(());
    }
    *left -= 1;
    Ok(())
}

/// An op just pushed one frame (the callee): runs it to its return, its native body when it has one, else the interpreter on
/// this native stack. One budget unit at the entry and one at the return, as the run loop charges a frame switch (the one at
/// the return is taken without a yield: the value is in hand, the next back edge or call yields). The value its caller
/// receives comes back (not pushed).
pub fn run_callee<H: Host + 'static>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, left: &mut u64) -> Result<Value, Box<Trap>> {
    let v = run_interp(vm, host, fib, left)?;
    *left = left.saturating_sub(1);
    Ok(v)
}

/// Interprets the frame on top from its current pc until it returns; the value its caller receives comes back (not pushed).
/// It runs on this native stack (not `call_sync`: a sleep inside suspends the whole stack). A trap settled below the frame, a
/// deleted caller stopped, a `waitfor = FALSE` split below it: `Err(Resume(d))`.
pub fn run_interp<H: Host + 'static>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, left: &mut u64) -> Result<Value, Box<Trap>> {
    use crate::vm::{Exit, Outcome};
    let floor = fib.frames.len();
    let Some(f) = fib.frames.last() else { return Err(Box::new(Trap::Resume(0))) };
    let gives = !matches!(f.mode, crate::vm::RetMode::Discard);
    loop {
        let r = if vm.profile { vm.run_loop::<true, H>(host, fib, left, floor) } else { vm.run_loop::<false, H>(host, fib, left, floor) };
        let why = match r {
            Err(e) => return Err(Box::new(Trap::Fatal(Box::new(e)))),
            Ok(Exit::Below(false)) if fib.frames.len() + 1 == floor => {
                return Ok(if gives { fib.stack.pop().unwrap_or(Value::Null) } else { Value::Null });
            }
            Ok(Exit::Below(_)) => return Err(Box::new(Trap::Resume(fib.frames.len() as u32))),
            Ok(Exit::Out(Outcome::Done(_))) => return Err(Box::new(Trap::Resume(0))),
            // The loop split a `waitfor = FALSE` sleep already (`Vm::settle`): this one suspends the stack.
            Ok(Exit::Out(why)) => why,
        };
        match park_native(vm, host, fib, why) {
            // Woken, or frames at the top ended while it slept: the loop goes on (its floor check sees the latter).
            Ok(()) => {}
            Err(t) if matches!(*t, Trap::Resume(_)) => {}
            Err(t) => return Err(t),
        }
        *left = vm.aot.wake_budget;
    }
}

/// `sleep`/a spent budget under a native body (its frame's pc written): `waitfor = FALSE` frames split off as the run loop
/// splits them (`Err(Resume(k))` to the frame that goes on), else the fiber's native stack suspends to the scheduler. Woken:
/// `Ok(())`; killed asleep: `Err(Cancel)`; `src` deleted while asleep: the frames stop, `Err(Resume(d))`.
pub fn suspend<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, why: crate::vm::Outcome) -> Result<(), Box<Trap>> {
    if let crate::vm::Outcome::Sleep(d) = why {
        // `set waitfor = FALSE` somewhere in the chain: the run loop's split (the caller goes on with null, the rest sleeps on
        // as a fiber of its own that the interpreter finishes from the frames' pcs).
        let Some(f) = fib.frames.last() else { return Err(Box::new(Trap::Resume(0))) };
        let (proc, pc) = (f.proc, f.pc);
        let image = vm.image.clone();
        match vm.settle(host, fib, &image, proc, pc, Ok(Step::Sleep(d))) {
            Ok(None) => return Err(Box::new(Trap::Resume(fib.frames.len() as u32))),
            Ok(Some(_)) => {}
            Err(e) => return Err(Box::new(Trap::Fatal(Box::new(e)))),
        }
    }
    park_native(vm, host, fib, why)
}

/// Suspends the fiber's native stack with `why` (what [`Vm::run`] returns) and takes it up again when the fiber runs next, as
/// a slice ends and starts: the places counted while it sleeps, a host answer it waits for, a deleted `src` ending its frames
/// (`Err(Resume(d))`). Killed while suspended: `Err(Cancel)`, and nothing is touched.
pub(crate) fn park_native<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, why: crate::vm::Outcome) -> Result<(), Box<Trap>> {
    let s = vm.aot.suspender;
    if s == 0 {
        return Err(Box::new(Trap::Fatal(Box::new(crate::vm::VmError {
            message: "a native body suspended off a native stack".into(),
            proc: fib.frames.last().map(|f| f.proc),
            pc: 0,
            unimplemented: None,
        }))));
    }
    let mut next = why;
    loop {
        let out: Result<crate::vm::Outcome, crate::vm::VmError> = Ok(next);
        vm.pause_fiber(host, fib, &out);
        vm.aot.pending = out.ok();
        // SAFETY: `s` is the handle of the stack this code runs on (set when the slice started it, restored below after each
        // wake); it lives as long as the body runs.
        let wake = unsafe { &*(s as *const crate::stack::Suspend) }.suspend();
        if wake == crate::stack::Wake::Cancel {
            return Err(Box::new(Trap::Cancel));
        }
        vm.aot.suspender = s;
        match vm.wake_fiber(host, fib) {
            crate::vm::Woken::Run(false) => return Ok(()),
            crate::vm::Woken::Run(true) | crate::vm::Woken::Done(_) => return Err(Box::new(Trap::Resume(fib.frames.len() as u32))),
            crate::vm::Woken::Sleep(d) => next = crate::vm::Outcome::Sleep(d),
        }
    }
}

impl<H: 'static> Clone for Entry<H> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<H: 'static> Copy for Entry<H> {}

/// The installed bodies by proc and what the install did ([`Vm::install_aot`]).
#[derive(Default)]
pub(crate) struct AotState {
    /// `Vec<Option<NativeBody<H>>>` by proc index, for the host type the bodies were made for.
    table: Option<Box<dyn Any>>,
    /// Frames the run loop ran through a generated body (counted per entry into a body).
    pub entered: u64,
    /// Number-run checks that failed (`deopt`) and instructions a body ran through `fallback` (a pc with no arm, or after a
    /// deopt), by proc index: what a body hands back to the interpreter (the boot report prints the top rows).
    /// Failed number checks and fallback instructions, indexed by proc (a counter bump per instruction must be cheap: a hash
    /// map entry per fallback instruction cost the boot measurably, aot-3).
    pub deopts: Vec<u64>,
    pub fallbacks: Vec<u64>,
    /// Bodies are installed: the run loop counts its frame switches by kind ([`AotState::note_transition`]).
    pub counting: bool,
    /// Frame switches of the run loop, `[cause][from generated][to generated]`; cause 0 a run starts (no segment before it in
    /// this loop), 1 a call (the frame count grew), 2 a return (it shrank), 3 the same frame again (an `exec` left to the loop,
    /// a budget charge, a trap settled).
    pub transitions: [[[u64; 2]; 2]; 4],
    /// Direct calls ([`call_direct`]): a generated body ran its generated callee itself, on the native stack.
    pub direct_calls: u64,
    /// ... and carried on after the callee returned (the rest left to the run loop: the callee slept, trapped, called an
    /// interpreted proc or spent the budget).
    pub direct_returns: u64,
    /// Calls a body handed to the run loop: the callee is interpreted, the native stack is deep, or the budget ran out.
    pub direct_declined: [u64; 3],
    /// Calls that cross between a body and the interpreter, by the interpreted proc at the boundary (aot-3): an interpreted
    /// callee a body called (the body leaves and is entered again when it returns), or an interpreted caller of a body. The
    /// boot report prints the top rows: the procs whose bodies would turn the most crossings into direct calls.
    pub crossings: Vec<u64>,
    /// The running slice's native stack handle ([`suspend`] switches out through it), as an address; 0 off a native stack.
    pub(crate) suspender: usize,
    /// Why a native stack suspended ([`suspend`]), for [`Vm::run`] to return.
    pub(crate) pending: Option<crate::vm::Outcome>,
    /// The budget of the slice that resumed a suspended native stack: what its body goes on with.
    pub(crate) wake_budget: u64,
    /// Generated frames on the native stack now, and the stack address where the outermost one started.
    direct_depth: u32,
    direct_base: usize,
}

impl AotState {
    /// A slice starts on a stack of its own (`Vm::run`, aot-9): the direct-call stack guard measures from there, and the caller's
    /// guard state comes back when the slice ends.
    pub(crate) fn enter_stack(&mut self) -> (u32, usize) {
        let was = (self.direct_depth, self.direct_base);
        self.direct_depth = 0;
        was
    }

    pub(crate) fn leave_stack(&mut self, was: (u32, usize)) {
        (self.direct_depth, self.direct_base) = was;
    }

    /// The run loop switches to a segment `(generated, frame count)`; `prev` is the segment before it in this loop.
    #[inline(always)]
    pub(crate) fn note_transition(&mut self, prev: Option<(bool, usize)>, next: (bool, usize)) {
        let (cause, from) = match prev {
            None => (0, next.0),
            Some((g, d)) if next.1 > d => (1, g),
            Some((g, d)) if next.1 < d => (2, g),
            Some((g, _)) => (3, g),
        };
        self.transitions[cause][from as usize][next.0 as usize] += 1;
    }
}

/// What [`Vm::install_aot`] did.
#[derive(Debug, Default, Clone)]
pub struct AotReport {
    /// Bodies offered (distinct shapes).
    pub offered: usize,
    /// Procs that run a generated body.
    pub installed: usize,
    /// `aot: stale <path>: body changed` (a body was generated from a proc of this path, no proc of the path has its shape now).
    pub stale: Vec<String>,
    /// Procs whose shape has a body but that `BWORLD_AOT` did not select.
    pub not_selected: usize,
    /// Bodies with direct field sites (aot-5) and how many of them were left off: proven on another program, or a site's slot
    /// differs from the layout now.
    pub pinned: usize,
    pub pinned_off: usize,
}

impl AotReport {
    pub fn summary(&self) -> String {
        format!(
            "aot: {} generated bodies, {} procs installed, {} stale, {} not selected, {} with direct fields ({} left off)",
            self.offered,
            self.installed,
            self.stale.len(),
            self.not_selected,
            self.pinned,
            self.pinned_off
        )
    }
}

/// `BWORLD_AOT`: which procs may run a generated body.
pub enum Select {
    All,
    None,
    Paths(std::collections::HashSet<Vec<u8>>),
}

impl Select {
    pub fn from_env() -> Select {
        match std::env::var("BWORLD_AOT") {
            Err(_) => Select::All,
            Ok(s) => Select::parse(&s),
        }
    }

    pub fn parse(s: &str) -> Select {
        let s = s.trim();
        if s.is_empty() || s == "0" {
            return Select::None;
        }
        if s == "1" || s == "all" {
            return Select::All;
        }
        let text = match s.strip_prefix('@') {
            Some(file) => std::fs::read_to_string(file).unwrap_or_else(|e| {
                eprintln!("aot: BWORLD_AOT=@{file}: {e} (nothing selected)");
                String::new()
            }),
            None => s.replace('|', "\n"),
        };
        Select::Paths(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| l.as_bytes().to_vec()).collect())
    }

    fn chosen(&self, path: &[u8]) -> bool {
        match self {
            Select::All => true,
            Select::None => false,
            Select::Paths(p) => p.contains(path),
        }
    }
}

impl Vm {
    /// Install generated bodies for host type `H`: every proc whose [`shape_hash`] has an entry and that `select` chooses runs
    /// it. Replaces what was installed before.
    pub fn install_aot<H: Host + 'static>(&mut self, entries: &[Entry<H>], select: &Select) -> AotReport {
        let image = self.image.clone();
        let shapes: Vec<u64> = (0..image.procs.len()).map(|i| shape_hash(&image, ProcId(i as u32))).collect();
        // Bodies with direct field sites (aot-5, `runtime/docs/aot.md` "Fixed field positions") install only on the program they
        // were proven on, and only while each site's slot is what the layout gives now.
        let mut report = AotReport::default();
        let pinned = entries.iter().any(|e| e.program != 0);
        let program = if pinned { program_fingerprint(&image, &shapes) } else { 0 };
        let mut layout = pinned.then(|| Layout::new(image.clone()));
        let mut by_shape: std::collections::HashMap<u64, NativeBody<H>> = std::collections::HashMap::with_capacity(entries.len());
        for e in entries {
            if e.program != 0 {
                report.pinned += 1;
                let fits = e.program == program && layout.as_mut().is_some_and(|l| e.fields.iter().all(|(c, n, slot, write)| l.direct_by_text(c, n, *write) == Some(*slot)));
                if !fits {
                    report.pinned_off += 1;
                    if std::env::var_os("BWORLD_AOT_TRACE").is_some() {
                        eprintln!("aot: {} left off: proven on program {:016x}, this is {program:016x}, or a field slot moved", e.label, e.program);
                    }
                    continue;
                }
            }
            by_shape.entry(e.shape).or_insert(e.body);
        }
        report.offered = by_shape.len();
        let mut table: Vec<Option<NativeBody<H>>> = vec![None; image.procs.len()];
        // Paths that still have a proc of a generated shape (the rest of the labels are stale).
        let mut fresh: std::collections::HashSet<&[u8]> = std::collections::HashSet::new();
        for (i, d) in image.procs.iter().enumerate() {
            let shape = shapes[i];
            let Some(body) = by_shape.get(&shape) else { continue };
            let path = d.path.map(|p| image.string(p)).unwrap_or(b"");
            fresh.insert(path);
            if !select.chosen(path) {
                report.not_selected += 1;
                continue;
            }
            table[i] = Some(*body);
            report.installed += 1;
        }
        let paths: std::collections::HashSet<&[u8]> = image.procs.iter().filter_map(|d| d.path.map(|p| image.string(p))).collect();
        for e in entries {
            let l = e.label.as_bytes();
            if paths.contains(l) && !fresh.contains(l) {
                report.stale.push(format!("aot: stale {}: body changed", e.label));
            }
        }
        report.stale.sort();
        report.stale.dedup();
        self.aot.table = (report.installed > 0).then(|| Box::new(table) as Box<dyn Any>);
        self.aot.counting = report.installed > 0;
        if std::env::var_os("BWORLD_AOT_TRACE").is_some() {
            eprintln!("{}", report.summary());
            for s in &report.stale {
                eprintln!("{s}");
            }
        }
        report
    }

    /// The generated body installed for `proc` when the bodies were made for host type `H` ([`Host::aot_body`]).
    #[inline]
    pub fn aot_body<H: 'static>(&self, proc: ProcId) -> Option<NativeBody<H>> {
        let t = self.aot.table.as_ref()?.downcast_ref::<Vec<Option<NativeBody<H>>>>()?;
        t.get(proc.index()).copied().flatten()
    }

    /// Frames run through a generated body so far.
    pub fn aot_entered(&self) -> u64 {
        self.aot.entered
    }

    /// The run loop's frame switches by kind, one line each (`[cause][from][to]`, [`AotState::transitions`]): `start`, `call`,
    /// `return`, `same`, each `interp->interp`, `interp->gen`, `gen->interp`, `gen->gen`.
    pub fn aot_transitions(&self) -> String {
        let mode = |g: usize| if g == 1 { "gen" } else { "interp" };
        let mut out = String::new();
        for (c, name) in ["start", "call", "return", "same"].iter().enumerate() {
            let cells: Vec<String> = (0..2)
                .flat_map(|f| (0..2).map(move |t| (f, t)))
                .map(|(f, t)| format!("{}->{} {}", mode(f), mode(t), self.aot.transitions[c][f][t]))
                .collect();
            out.push_str(&format!("{name}: {}\n", cells.join(", ")));
        }
        let d = self.aot.direct_declined;
        out.push_str(&format!(
            "direct: {} calls, {} returns; declined {} interpreted callee, {} deep stack, {} budget\n",
            self.aot.direct_calls, self.aot.direct_returns, d[0], d[1], d[2]
        ));
        out
    }

    /// Failed number-run checks and fallback instructions so far, by proc, heaviest first: `(proc, deopts, fallbacks)`.
    pub fn aot_handbacks(&self) -> Vec<(ProcId, u64, u64)> {
        let n = self.aot.deopts.len().max(self.aot.fallbacks.len());
        let get = |v: &Vec<u64>, i: usize| v.get(i).copied().unwrap_or(0);
        let mut out: Vec<(ProcId, u64, u64)> = (0..n)
            .map(|i| (ProcId(i as u32), get(&self.aot.deopts, i), get(&self.aot.fallbacks, i)))
            .filter(|r| r.1 + r.2 > 0)
            .collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.1 + r.2));
        out
    }

    /// Calls across a body's boundary so far, by the interpreted proc at the boundary, heaviest first ([`AotState::crossings`]).
    pub fn aot_crossings(&self) -> Vec<(ProcId, u64)> {
        let mut out: Vec<(ProcId, u64)> =
            self.aot.crossings.iter().enumerate().filter(|r| *r.1 > 0).map(|(i, n)| (ProcId(i as u32), *n)).collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.1));
        out
    }

    /// The decoded form of `proc` (what the generator emits from; the same decoder the interpreter runs).
    pub fn aot_decoded(&mut self, proc: ProcId) -> Arc<[Fast]> {
        self.fast_code(proc)
    }
}

// ---- The shape a body was generated from. ----

/// The shape and program hash: one word mixed per step (rotate, xor, multiply, as rustc's Fx hash), not FNV's one byte per
/// step. The install hashes every instruction of every proc once per boot; byte-wise FNV made that about 0.3 s of the boot's
/// interpreter-thread CPU with bodies on (aot-6 attribution, `runtime/docs/aot.md`). The keys are not stored anywhere but the
/// generated code and the type inference table, both written for one image by this same function.
struct Mix(u64);

impl Mix {
    const K: u64 = 0x517c_c1b7_2722_0a95;
    fn new() -> Mix {
        Mix(0xcbf2_9ce4_8422_2325)
    }
    #[inline(always)]
    fn word(&mut self, w: u64) {
        self.0 = (self.0.rotate_left(5) ^ w).wrapping_mul(Self::K);
    }
    #[inline(always)]
    fn u32(&mut self, v: u32) {
        self.word(u64::from(v));
    }
    #[inline(always)]
    fn tag(&mut self, t: u8) {
        // Tags and words share one stream: a tag is kept apart from a word of the same value by the high bit.
        self.word(u64::from(t) | 1 << 40);
    }
}

impl std::hash::Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for c in &mut chunks {
            self.word(u64::from_le_bytes(c.try_into().unwrap_or([0; 8])));
        }
        let rest = chunks.remainder();
        if !rest.is_empty() {
            let mut b = [0u8; 8];
            b[..rest.len()].copy_from_slice(rest);
            self.word(u64::from_le_bytes(b) | (rest.len() as u64) << 56);
        }
    }
}

/// The field layout a generated body's direct sites use (aot-5, `runtime/docs/aot.md` "Fixed field positions"): the host's own
/// slots ([`rustydream_image::layout::types::TypeTable`], the table bworld stores objects by) and the names the field cache never
/// caches. The generator asks it which sites may read a slot directly; the install asks it again for each site of a body.
pub struct Layout {
    image: Arc<ProgramImage>,
    names: rustydream_image::layout::names::Names,
    types: rustydream_image::layout::types::TypeTable,
    /// Names some type declares `var/global` (the object's variable is the global): never a slot.
    static_names: Vec<bool>,
    /// `/regex`: its objects keep their variables in the interpreter (`fieldic.rs`).
    regex: Option<rustydream_image::TypeId>,
}

impl Layout {
    pub fn new(image: Arc<ProgramImage>) -> Self {
        let names = rustydream_image::layout::names::Names::new(image.clone());
        let types = rustydream_image::layout::types::TypeTable::build(&image, &names);
        let static_names = crate::fieldic::static_decl_names(&image);
        let regex = types.by_path("/regex");
        Layout { image, names, types, static_names, regex }
    }

    /// The slot a body may read (with `write`, also store plainly) for `name` on an object of `class` or a subtype: the class
    /// stores it at one slot in its whole subtree ([`TypeTable::stored_field`](rustydream_image::layout::types::TypeTable::stored_field)),
    /// and none of the field cache's exclusions applies (the static form of `fieldic.rs` `ic_cacheable`: `vars`, `parent_type`,
    /// a `var/global` name, a class whose subtree meets `/regex`). `None`: the site keeps the field cache.
    pub fn direct(&self, class: rustydream_image::TypeId, name: rustydream_image::StrId, write: bool) -> Option<u32> {
        self.direct_or_why(class, name, write).ok()
    }

    /// [`Layout::direct`], or why the site is not direct (for the list of sites a typed field would make direct).
    pub fn direct_or_why(&self, class: rustydream_image::TypeId, name: rustydream_image::StrId, write: bool) -> Result<u32, &'static str> {
        if crate::fieldic::uncached_name(&self.image, &self.static_names, name) {
            return Err("built-in or uncached name");
        }
        if let Some(r) = self.regex {
            if self.types.is_a(class, r) || self.types.is_a(r, class) {
                return Err("regex type");
            }
        }
        let f = self.types.stored_field(&self.names, class, name).ok_or("no stored field of that name on the type")?;
        if write && !f.plain_write {
            return Err("write is not plain (setter or side effect)");
        }
        Ok(f.slot)
    }

    /// [`Layout::direct`] by class path and variable name (what an [`Entry`] lists, with whether a site writes). A name the
    /// program does not spell gets a new id, which no type has: `None`.
    pub fn direct_by_text(&mut self, class: &str, name: &str, write: bool) -> Option<u32> {
        let t = self.types.by_path(class)?;
        let n = self.names.intern(name.as_bytes());
        self.direct(t, n, write)
    }

    pub fn type_by_path(&self, path: &str) -> Option<rustydream_image::TypeId> {
        self.types.by_path(path)
    }
}

/// What a proof about receivers was made on (aot-5): every proc's [`shape_hash`] in proc order, and the program's types,
/// globals and map instances as stored (their variables, defaults and overrides), so any change anywhere gives another value.
pub fn program_fingerprint(image: &ProgramImage, shapes: &[u64]) -> u64 {
    use std::hash::Hasher as _;
    let mut h = Mix::new();
    h.u32(shapes.len() as u32);
    for s in shapes {
        h.u32(*s as u32);
        h.u32((*s >> 32) as u32);
    }
    let d = image.data_fingerprint();
    h.u32(d as u32);
    h.u32((d >> 32) as u32);
    h.finish()
}

/// The shape of `proc`'s body: what a generated body depends on. Opcodes, the instruction count, and per operand its kind with
/// every payload a body bakes in (targets, words, local and argument indices, number constants); payloads that are image ids
/// (strings, procs, types, globals, resources) are masked, a body reads them from the decoded form. Two procs of one shape run
/// the same generated body correctly.
pub fn shape_hash(image: &ProgramImage, proc: ProcId) -> u64 {
    let code = &image.procs[proc.index()].code;
    let mut h = Mix::new();
    h.u32(code.len() as u32);
    for insn in code {
        h.u32(insn.opcode);
        h.u32(insn.operands.len() as u32);
        for o in &insn.operands {
            shape_operand(&mut h, o);
        }
    }
    h.0
}

fn shape_value(h: &mut Mix, v: &ImgValue) {
    match &v.constant {
        Const::Number(bits) => {
            h.tag(1);
            h.u32(*bits);
        }
        Const::Null => h.tag(2),
        other => {
            // Kind only: strings, types, resources are image ids.
            h.tag(3);
            std::hash::Hash::hash(&std::mem::discriminant(other), h);
        }
    }
    h.u32(u32::from(v.tag_hi));
}

fn shape_operand(h: &mut Mix, o: &Operand) {
    match o {
        Operand::Word(w) => {
            h.tag(10);
            h.u32(*w);
        }
        Operand::Str(_) => h.tag(11),
        Operand::Proc(_) => h.tag(12),
        Operand::Target(t) => {
            h.tag(13);
            h.u32(*t);
        }
        Operand::Value(v) => {
            h.tag(14);
            shape_value(h, v);
        }
        Operand::Var(v) => {
            h.tag(15);
            shape_var(h, v);
        }
        Operand::Switch { cases, default } => {
            h.tag(16);
            h.u32(cases.len() as u32);
            for (v, t) in cases {
                shape_value(h, v);
                h.u32(*t);
            }
            h.u32(*default);
        }
        Operand::PickSwitch { cases, default } => {
            h.tag(17);
            h.u32(cases.len() as u32);
            for (p, t) in cases {
                h.u32(*p);
                h.u32(*t);
            }
            h.u32(*default);
        }
        Operand::RangeSwitch { ranges, exact, default } => {
            h.tag(18);
            h.u32(ranges.len() as u32);
            for (a, b, t) in ranges {
                shape_value(h, a);
                shape_value(h, b);
                h.u32(*t);
            }
            h.u32(exact.len() as u32);
            for (v, t) in exact {
                shape_value(h, v);
                h.u32(*t);
            }
            h.u32(*default);
        }
        Operand::PickProb(ts) => {
            h.tag(19);
            h.u32(ts.len() as u32);
            for t in ts {
                h.u32(*t);
            }
        }
    }
}

fn shape_var(h: &mut Mix, v: &VarRef) {
    match v {
        VarRef::Arg(n) => {
            h.tag(30);
            h.u32(*n);
        }
        VarRef::Local(n) => {
            h.tag(31);
            h.u32(*n);
        }
        VarRef::SetCache(a, b) => {
            h.tag(32);
            shape_var(h, a);
            shape_var(h, b);
        }
        VarRef::Initial(a) => {
            h.tag(33);
            shape_var(h, a);
        }
        VarRef::IsSaved(a) => {
            h.tag(34);
            shape_var(h, a);
        }
        other => {
            // The variant only: the payloads left (a field or proc name, a global) are image ids.
            h.tag(35);
            std::hash::Hash::hash(&std::mem::discriminant(other), h);
        }
    }
}

// ---- What generated bodies call (besides the `Vm::op_*` methods). ----
//
// A body's code is a sequence of calls into the small functions below, one per instruction, each taking the body's context
// (`Cx`) and the instruction's pc: the reclaim check, `at` and the frame's pc, the operation, and how the body goes on, all out
// of line. A call site is a few bytes, so the code a boot runs through stays small (generated code an instruction is what the
// boot's time went to when every instruction was written out: `runtime/docs/aot.md`, "Boot"); the functions are shared by
// every body and stay hot. Only number runs (`Virt` in aot-gen) are written inline.

/// A helper's answer when the body goes on with the next instruction.
pub const FALL: usize = usize::MAX - 1;
/// A helper's answer when the body must leave: the flow it leaves with is in [`Cx::out`].
pub const LEAVE: usize = usize::MAX;

/// What a generated body works on, made once per entry into the body: the run loop's arguments, the frame count at entry
/// (`depth`: an `exec` that leaves it unchanged stayed in the frame) and the flow the body leaves with.
pub struct Cx<'a, H> {
    pub vm: &'a mut Vm,
    pub host: &'a mut H,
    pub fib: &'a mut Fiber,
    pub code: &'a [Insn],
    pub fast: &'a [Fast],
    /// The pc of the instruction that left (the run loop reports a trap there): written when a helper leaves.
    pub at: &'a mut usize,
    /// The run loop's slice budget.
    pub left: &'a mut u64,
    pub depth: usize,
    /// The flow the body leaves with. Every exit takes it ([`Cx::take_out`], which leaves `Flow::Same`, owning nothing), so
    /// `Cx` has no drop glue: as a plain `Flow` its out-of-line drop ran at every body exit (151 of 63 k pc samples, aot-6).
    pub out: std::mem::ManuallyDrop<Flow>,
}

impl<'a, H: Host> Cx<'a, H> {
    #[inline(always)]
    pub fn new(vm: &'a mut Vm, host: &'a mut H, fib: &'a mut Fiber, code: &'a [Insn], fast: &'a [Fast], at: &'a mut usize, left: &'a mut u64) -> Self {
        let depth = fib.frames.len();
        Cx { vm, host, fib, code, fast, at, left, depth, out: std::mem::ManuallyDrop::new(Flow::Same) }
    }

    /// The frame's pc (where a body entry starts).
    #[inline(always)]
    pub fn pc(&mut self) -> usize {
        Vm::frame(self.fib).pc
    }

    /// The reclaim check before the body's first instruction (the run loop calls a body without its own). [`LEAVE`] when
    /// the pass changed the frame on top, else the frame's pc.
    #[inline(always)]
    pub fn entry(&mut self) -> usize {
        if due(self.vm, self.host, self.fib) {
            *self.out = Flow::Out(Ok(Step::Next));
            return LEAVE;
        }
        Vm::frame(self.fib).pc
    }

    /// The flow the body leaves with ([`LEAVE`]).
    #[inline(always)]
    pub fn take_out(&mut self) -> Flow {
        std::mem::replace(&mut *self.out, Flow::Same)
    }

    /// Leave from the instruction at `pc` with `f`.
    #[inline(always)]
    fn leave(&mut self, pc: usize, f: Flow) -> usize {
        *self.at = pc;
        *self.out = f;
        LEAVE
    }

    /// The loop's work before an instruction: a reclaim pass that is due runs (and the body leaves when it changed the frame on
    /// top), the frame's pc moves past the instruction. `false`: leave.
    #[inline(always)]
    fn begin(&mut self, pc: usize) -> bool {
        if due(self.vm, self.host, self.fib) {
            self.leave(pc, Flow::Out(Ok(Step::Next)));
            return false;
        }
        set_pc(self.fib, pc + 1);
        true
    }

    /// The interpreter loop's reclaim check before the instruction after one that may have let a value go (aot-3): the
    /// reclaim flag is set only when a count reaches zero or a held value is let go, which the cheap helpers' number cases
    /// never do, so the check sits after every op that can (an `xk` op, a slow path, `Line`) and at the body's entry, and
    /// a reclaim runs at the same instruction as in the loop. `r` is the op's answer; [`LEAVE`] when the pass changed the
    /// frame on top (the frame's pc is already the next instruction's).
    #[inline(always)]
    fn post(&mut self, r: usize) -> usize {
        if r != LEAVE && due(self.vm, self.host, self.fib) {
            *self.out = Flow::Out(Ok(Step::Next));
            return LEAVE;
        }
        r
    }

    /// The pc a jump or a stay goes to: [`FALL`] when it is the next instruction.
    #[inline(always)]
    fn goto(&mut self, pc: usize) -> usize {
        let p = Vm::frame(self.fib).pc;
        if p == pc + 1 { FALL } else { p }
    }

    /// How the body goes on after the op at `pc` returned `fl`: as the interpreter loop treats it. `jump`: the op may move the
    /// pc. A call that pushed one frame runs a generated callee directly ([`call_direct`]).
    #[inline(always)]
    fn then(&mut self, pc: usize, fl: Flow, jump: bool) -> usize {
        match fl {
            Flow::Same if jump => self.goto(pc),
            Flow::Same => FALL,
            Flow::Back => {
                if back_edge(self.vm, self.fib, self.left) {
                    self.goto(pc)
                } else {
                    self.leave(pc, Flow::Out(Ok(Step::Next)))
                }
            }
            Flow::Out(Ok(Step::Next)) if self.fib.frames.len() == self.depth => {
                if back_edge(self.vm, self.fib, self.left) {
                    self.goto(pc)
                } else {
                    self.leave(pc, Flow::Out(Ok(Step::Next)))
                }
            }
            Flow::Out(Ok(Step::Next)) if self.fib.frames.len() == self.depth + 1 => match call_direct(self, pc) {
                FALL => self.goto(pc),
                n => n,
            },
            other => self.leave(pc, other),
        }
    }

    /// A straight op's flow: anything but carrying on leaves. (The variants are named: a wildcard arm makes the carry-on path
    /// call the flow's drop glue.)
    #[inline(always)]
    fn straight(&mut self, pc: usize, fl: Flow) -> usize {
        match fl {
            Flow::Same | Flow::Back => FALL,
            Flow::Out(r) => self.leave(pc, Flow::Out(r)),
        }
    }
}

/// One more in a per-proc counter.
#[inline(always)]
pub(crate) fn bump(v: &mut Vec<u64>, proc: u32) {
    let i = proc as usize;
    if i >= v.len() {
        v.resize(i + 1, 0);
    }
    v[i] += 1;
}

/// Set the running frame's pc.
#[inline(always)]
pub fn set_pc(fib: &mut Fiber, pc: usize) {
    Vm::frame(fib).pc = pc;
}

/// The interpreter loop's check before each instruction: a reclaim pass that is due runs now. `true`: the body must leave (the
/// pass changed the frame on top).
#[inline(always)]
pub fn due<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber) -> bool {
    if vm.nest == 0 && host.lists().rc.due {
        return reclaim_now(vm, host, fib);
    }
    false
}

#[cold]
#[inline(never)]
fn reclaim_now<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber) -> bool {
    let proc = fib.frames.last().map(|f| f.proc);
    vm.reclaim(host, fib, &[]);
    fib.frames.last().map(|f| f.proc) != proc
}

/// A loop back-edge was taken: charge the slice budget as the loop does (`false`: the budget is spent, leave so the loop
/// yields), and answer a stall dump.
#[inline(always)]
pub fn back_edge(vm: &mut Vm, fib: &Fiber, left: &mut u64) -> bool {
    if *left == 0 {
        return false;
    }
    *left -= 1;
    if crate::vm::DUMP_REQUEST.load(std::sync::atomic::Ordering::Relaxed) {
        vm.stall_dump(fib);
    }
    true
}

/// Native stack a chain of direct calls may use ([`call_direct`]): past it a call goes back to the run loop. The interpreter
/// runs on the main thread (1 MB on Windows), and nested synchronous calls (`call_sync`) need the rest.
const DIRECT_STACK: usize = 256 * 1024;

/// The op at the caller's pc pushed one frame (a call): when its proc has a generated body, run that body here, on the native
/// stack, instead of leaving to the run loop and being entered again at the caller's pc when the callee returns (the run loop's
/// frame switch and the body's dispatch on the pc, twice a call). What the run loop does at a frame switch is done here: one
/// unit of the slice budget at the entry and one at the return, the stall dump. Any other outcome of the callee (it called an
/// interpreted proc, slept, trapped, spent the budget) leaves to the run loop with the frames as they are, as if the call had
/// left at once: no live state is held in Rust across a call, so the run loop goes on from the frames. [`FALL`]: the callee
/// returned, the caller goes on.
#[inline(never)]
fn call_direct<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    let proc = Vm::frame(cx.fib).proc;
    let Some(body) = cx.host.aot_body(cx.vm, proc) else {
        cx.vm.aot.direct_declined[0] += 1;
        bump(&mut cx.vm.aot.crossings, proc.0);
        return cx.leave(pc, Flow::Out(Ok(Step::Next)));
    };
    let here = &proc as *const ProcId as usize;
    if cx.vm.aot.direct_depth == 0 {
        cx.vm.aot.direct_base = here;
    } else if cx.vm.aot.direct_base.saturating_sub(here) > DIRECT_STACK {
        cx.vm.aot.direct_declined[1] += 1;
        return cx.leave(pc, Flow::Out(Ok(Step::Next)));
    }
    // The run loop's frame switch into the callee.
    if !back_edge(cx.vm, cx.fib, cx.left) {
        cx.vm.aot.direct_declined[2] += 1;
        return cx.leave(pc, Flow::Out(Ok(Step::Next)));
    }
    cx.vm.aot.entered += 1;
    cx.vm.aot.direct_calls += 1;
    // The callee's code and decoded form, borrowed for the call without the two reference-count updates a clone of each
    // `Arc` costs (aot-3). SAFETY: the Vm holds its image for its whole life (`Vm::image` is set once, in `Vm::new`), and an
    // entry of `Vm::fast` is set once (`fast_code`) and never replaced or dropped, so both slices outlive the call while the
    // body has the Vm mutably.
    let i = proc.index();
    let fast: *const [Fast] = match cx.vm.fast.get(i) {
        Some(Some(f)) => Arc::as_ptr(f),
        _ => Arc::as_ptr(&cx.vm.fast_code(proc)),
    };
    let code: *const [Insn] = &cx.vm.image.procs[i].code[..];
    *cx.at = Vm::frame(cx.fib).pc;
    cx.vm.aot.direct_depth += 1;
    let fl = body(cx.vm, cx.host, cx.fib, unsafe { &*code }, unsafe { &*fast }, cx.at, cx.left);
    cx.vm.aot.direct_depth -= 1;
    match fl {
        // The callee returned to this frame: the run loop's frame switch back to it, then the body goes on at its pc.
        Flow::Out(Ok(Step::Next)) | Flow::Same | Flow::Back if cx.fib.frames.len() == cx.depth => {
            if !back_edge(cx.vm, cx.fib, cx.left) {
                return cx.leave(pc, Flow::Out(Ok(Step::Next)));
            }
            cx.vm.aot.direct_returns += 1;
            FALL
        }
        // Anything else leaves as the callee left: `at` is where the callee left (a trap is reported there).
        Flow::Out(Ok(Step::Next)) | Flow::Same | Flow::Back => {
            *cx.out = Flow::Out(Ok(Step::Next));
            LEAVE
        }
        other => {
            *cx.out = other;
            LEAVE
        }
    }
}

/// The decoded form's variant as a number (what a body's call to [`xk`] names: the generator writes `fast_tag` of the
/// instruction it was generated from).
#[inline(always)]
pub fn fast_tag(f: &Fast) -> u8 {
    match f {
        Fast::Generic { .. } => 0,
        Fast::NewNoArgs { .. } => 1,
        Fast::Nop { .. } => 2,
        Fast::Line { .. } => 3,
        Fast::SetArg { .. } => 4,
        Fast::GetDot { .. } => 5,
        Fast::SetDot { .. } => 6,
        Fast::GetSrc { .. } => 7,
        Fast::GetGlobal { .. } => 8,
        Fast::SetGlobal { .. } => 9,
        Fast::GetLocal { .. } => 10,
        Fast::GetArg { .. } => 11,
        Fast::SetLocal { .. } => 12,
        Fast::GetLocalField { .. } => 13,
        Fast::GetArgField { .. } => 14,
        Fast::GetSrcField { .. } => 15,
        Fast::GetCacheField { .. } => 16,
        Fast::SetLocalField { .. } => 17,
        Fast::SetSrcField { .. } => 18,
        Fast::SetCacheField { .. } => 19,
        Fast::PushNum { .. } => 20,
        Fast::Jmp { .. } => 21,
        Fast::JmpBack { .. } => 22,
        Fast::Jnz { .. } => 23,
        Fast::Jz { .. } => 24,
        Fast::Test { .. } => 25,
        Fast::PushNull { .. } => 26,
        Fast::PushStr { .. } => 27,
        Fast::Not { .. } => 28,
        Fast::IsNull { .. } => 29,
        Fast::JmpOr { .. } => 30,
        Fast::JmpAnd { .. } => 31,
        Fast::Ret { .. } => 32,
        Fast::End { .. } => 33,
        Fast::Pop { .. } => 34,
        Fast::PopN { .. } => 35,
        Fast::Teq { .. } => 36,
        Fast::Tne { .. } => 37,
        Fast::Cmp { .. } => 38,
        Fast::Arith { .. } => 39,
        Fast::ListGet { .. } => 40,
        Fast::ListSet { .. } => 41,
        Fast::IsType { .. } => 42,
        Fast::CallMethod { .. } => 43,
        Fast::IncLocal { .. } => 44,
        Fast::AugLocal { .. } => 45,
        Fast::Check2 { .. } => 46,
        Fast::ForRangeLocal { .. } => 47,
        Fast::CallGlob { .. } => 48,
        Fast::SrcVarsGet { .. } => 49,
        Fast::GetFlag { .. } => 50,
        Fast::PushCache { .. } => 51,
        Fast::PopCache { .. } => 52,
        Fast::SetCacheJz { .. } => 53,
        Fast::IsText { .. } => 54,
        Fast::PushConst { .. } => 55,
    }
}

/// One instruction the body has no helper of its own for: the loop's work around it (the reclaim check, `at` and the pc), the
/// operation, then how the body goes on (`T`: 0 stays in the frame or leaves, never jumps; 1 may call; 2 may jump; 3 a
/// return, the body leaves). `K` is the decoded form's variant the body was generated from ([`fast_tag`]): the operation is
/// the interpreter's own `step`, under a test of that variant, so each `(K, T)` is its own small function holding only that
/// variant's `op_*` method (no dispatch on the opcode at run time, no frame sized for every operation). [`FALL`], [`LEAVE`]
/// or the pc to go to.
#[inline(never)]
#[doc(hidden)]
pub fn xk_impl<H: Host, const K: u8, const T: u8>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    set_pc(cx.fib, pc + 1);
    let f = cx.fast[pc];
    let fl = if fast_tag(&f) == K { cx.vm.step(cx.host, cx.fib, &cx.code[pc], f) } else { step_other(cx, pc, f) };
    let r = match T {
        0 => cx.straight(pc, fl),
        1 => cx.then(pc, fl, false),
        2 => cx.then(pc, fl, true),
        _ => return cx.leave(pc, fl),
    };
    cx.post(r)
}

/// The receiver of a direct field site (aot-5): `R` 0 `src`, 1 local `i`, 2 argument `i`, 3 the Cache register.
#[inline(always)]
fn direct_recv<H: Host, const R: u8>(cx: &mut Cx<'_, H>, i: u32) -> Option<crate::ids::ObjId> {
    let v = match R {
        0 => Some(&Vm::frame(cx.fib).src),
        1 => cx.fib.local(i as usize),
        2 => cx.fib.arg(i as usize),
        _ => Some(&Vm::frame(cx.fib).cache),
    };
    match v {
        Some(Value::Obj(o)) => Some(*o),
        _ => None,
    }
}

/// `recv.name` at a direct site (aot-5, `runtime/docs/aot.md` "Fixed field positions"): the generator proved the receiver is
/// an object of a class that stores the name at `slot` (or null), so the value is read from the slot with no field-cache entry
/// and no type guard. What the op does besides the read is kept: the receiver becomes the Cache register (not for a Cache
/// receiver), the value is `live()`, the reclaim check follows. A receiver that is not a live object with that storage (null, a
/// deleted object) runs the interpreter's op (`K`, the decoded form's tag), which raises or answers exactly as before.
#[inline(never)]
#[doc(hidden)]
pub fn field_get_impl<H: Host, const R: u8, const K: u8>(cx: &mut Cx<'_, H>, pc: usize, i: u32, slot: u32) -> usize {
    if let Some(o) = direct_recv::<H, R>(cx, i) {
        if let Some(v) = cx.host.slot_get(o, slot) {
            if R != 3 {
                cx.vm.set_cache(cx.host, cx.fib, Value::Obj(o));
            }
            let v = Vm::live(cx.host, v);
            cx.fib.stack.push(v);
            return cx.post(FALL);
        }
    }
    xk_impl::<H, K, 0>(cx, pc)
}

/// `recv.name = v` at a direct site (aot-5): the slot is one whose write is a plain store ([`Layout::direct`] with `write`).
/// As [`field_get`], a receiver that is not a live object with that storage, or an empty stack, runs the interpreter's op.
#[inline(never)]
#[doc(hidden)]
pub fn field_set_impl<H: Host, const R: u8, const K: u8>(cx: &mut Cx<'_, H>, pc: usize, i: u32, slot: u32) -> usize {
    if cx.fib.stack.len() > Vm::frame(cx.fib).base {
        if let Some(o) = direct_recv::<H, R>(cx, i) {
            let v = cx.fib.stack.pop().unwrap_or(Value::Null);
            infer_note!(cx.host, crate::infercheck::Place::Field(cx.host.type_of(o), field_name(cx, pc)), &v);
            match cx.host.slot_put(o, slot, v) {
                Ok(()) => {
                    if R != 3 {
                        cx.vm.set_cache(cx.host, cx.fib, Value::Obj(o));
                    }
                    return cx.post(FALL);
                }
                Err(v) => cx.fib.stack.push(v),
            }
        }
    }
    xk_impl::<H, K, 0>(cx, pc)
}

/// The variable name of the field form at `pc` (the store check's note, `infer-check` builds only).
#[cfg(feature = "infer-check")]
fn field_name<H: Host>(cx: &Cx<'_, H>, pc: usize) -> rustydream_image::StrId {
    match cx.fast[pc] {
        Fast::SetLocalField { name, .. } | Fast::SetSrcField { name, .. } | Fast::SetCacheField { name, .. } => name,
        _ => rustydream_image::StrId(0),
    }
}

/// A decoded form other than the one the body was generated for (it cannot be: the shape matched): the interpreter's step.
#[cold]
#[inline(never)]
fn step_other<H: Host>(cx: &mut Cx<'_, H>, pc: usize, f: Fast) -> Flow {
    cx.vm.step(cx.host, cx.fib, &cx.code[pc], f)
}

/// The body's fallback arm: interpret the instruction at `pc` exactly as the loop would (the end of the code returns).
/// [`LEAVE`] or the pc to go to.
#[inline(never)]
#[doc(hidden)]
pub fn fallback_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    let proc = Vm::frame(cx.fib).proc.0;
    bump(&mut cx.vm.aot.fallbacks, proc);
    if pc >= cx.code.len() || pc >= cx.fast.len() {
        let fl = cx.vm.op_end(cx.host, cx.fib);
        return cx.leave(pc, fl);
    }
    if !cx.begin(pc) {
        return LEAVE;
    }
    let f = cx.fast[pc];
    let fl = cx.vm.step(cx.host, cx.fib, &cx.code[pc], f);
    let r = match cx.then(pc, fl, true) {
        FALL => pc + 1,
        n => n,
    };
    cx.post(r)
}

// ---- The cheap, frequent ops, each one out-of-line function per kind: the number case of its `Vm::op_*` method in place
// (with the shared number helpers `Vm::cmp_num` / `Vm::arith_num`), the method itself for anything else, so the behaviour
// stays the method's. ----

/// `Nop` (only the code's last one has code: a body skips the others, the next instruction's check stands for it).
#[inline(never)]
#[doc(hidden)]
pub fn nop_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    if !cx.begin(pc) {
        return LEAVE;
    }
    FALL
}

/// `Line`: a statement boundary (what `op_line` does).
#[inline(never)]
#[doc(hidden)]
pub fn line_impl<H: Host>(cx: &mut Cx<'_, H>, _pc: usize) -> usize {
    cx.vm.statement_boundary(cx.host, cx.fib);
    cx.post(FALL)
}

/// The `op_*` method of a cheap op when its number case does not apply. Inlined into each helper with `op` a constant (aot-4):
/// the boot's locals, arguments and tests are mostly objects, lists and texts, so this is the common path, not a cold one.
/// Out of line and `#[cold]` (aot-3) it cost the boot a second call, a dispatch on `op` and cold-section placement: 1,975 of the
/// top-300 boot's 81,384 pc samples were in it.
#[inline(always)]
fn slow<H: Host>(cx: &mut Cx<'_, H>, pc: usize, op: u8, n: u32) -> usize {
    set_pc(cx.fib, pc + 1);
    let fl = match op {
        0 => cx.vm.op_get_local(cx.host, cx.fib, n),
        1 => cx.vm.op_get_arg(cx.host, cx.fib, n),
        2 => cx.vm.op_set_local(cx.host, cx.fib, n),
        3 => cx.vm.op_cmp(cx.host, cx.fib, n as u16),
        4 => cx.vm.op_arith(cx.host, cx.fib, n as u16),
        5 => Vm::op_test(cx.fib),
        _ => Vm::op_not(cx.fib),
    };
    let r = cx.straight(pc, fl);
    cx.post(r)
}

/// GetVar of a local: a number is pushed as is (`live` and the clone matter only for references).
#[inline(never)]
#[doc(hidden)]
pub fn get_local_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize, i: u32) -> usize {
    if let Some(Value::Num(n)) = cx.fib.local(i as usize) {
        let n = *n;
        cx.fib.stack.push(Value::Num(n));
        return FALL;
    }
    slow(cx, pc, 0, i)
}

#[inline(never)]
#[doc(hidden)]
pub fn get_arg_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize, i: u32) -> usize {
    if let Some(Value::Num(n)) = cx.fib.arg(i as usize) {
        let n = *n;
        cx.fib.stack.push(Value::Num(n));
        return FALL;
    }
    slow(cx, pc, 1, i)
}

/// SetVar of a local: a number over a number or null is a plain store (`store_var` lets nothing go for those).
#[inline(never)]
#[doc(hidden)]
pub fn set_local_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize, i: u32) -> usize {
    let base = Vm::frame(cx.fib).base;
    if cx.fib.stack.len() > base {
        if let Some(Value::Num(n)) = cx.fib.stack.last() {
            let n = *n;
            if let Some(slot @ (Value::Num(_) | Value::Null)) = cx.fib.local_mut(i as usize) {
                *slot = Value::Num(n);
                cx.fib.stack.pop();
                return FALL;
            }
        }
    }
    slow(cx, pc, 2, i)
}

#[inline(never)]
#[doc(hidden)]
pub fn push_num_impl<H: Host>(cx: &mut Cx<'_, H>, _pc: usize, n: f32) -> usize {
    cx.fib.stack.push(Value::Num(n));
    FALL
}

#[inline(never)]
#[doc(hidden)]
pub fn push_null_impl<H: Host>(cx: &mut Cx<'_, H>, _pc: usize) -> usize {
    cx.fib.stack.push(Value::Null);
    FALL
}

/// Not of a number on top (`op_not` for anything else, and for a stack at the frame's base).
#[inline(never)]
#[doc(hidden)]
pub fn not_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    let len = cx.fib.stack.len();
    if len > Vm::frame(cx.fib).base {
        if let Some(Value::Num(n)) = cx.fib.stack.last() {
            let r = Value::bool(!Value::Num(*n).truthy());
            cx.fib.stack[len - 1] = r;
            return FALL;
        }
    }
    slow(cx, pc, 6, 0)
}

/// Tlt..Tge of two numbers on top: the boolean replaces them.
#[inline(never)]
#[doc(hidden)]
pub fn cmp_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize, op: u16) -> usize {
    let len = cx.fib.stack.len();
    if len >= Vm::frame(cx.fib).base + 2 {
        if let [Value::Num(x), Value::Num(y)] = &cx.fib.stack[len - 2..] {
            let r = Vm::cmp_num(op, *x, *y);
            cx.fib.stack.truncate(len - 1);
            cx.fib.stack[len - 2] = Value::bool(r);
            return FALL;
        }
    }
    slow(cx, pc, 3, u32::from(op))
}

/// Add..Bxor of two numbers on top: the result replaces them.
#[inline(never)]
#[doc(hidden)]
pub fn arith_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize, op: u16) -> usize {
    let len = cx.fib.stack.len();
    if len >= Vm::frame(cx.fib).base + 2 {
        if let [Value::Num(x), Value::Num(y)] = &cx.fib.stack[len - 2..] {
            if let Some(r) = Vm::arith_num(op, *x, *y) {
                cx.fib.stack.truncate(len - 1);
                cx.fib.stack[len - 2] = Value::Num(r);
                return FALL;
            }
        }
    }
    slow(cx, pc, 4, u32::from(op))
}

/// Test of a number on top.
#[inline(never)]
#[doc(hidden)]
pub fn test_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    let len = cx.fib.stack.len();
    if len > Vm::frame(cx.fib).base {
        if let Some(v @ Value::Num(_)) = cx.fib.stack.last() {
            let t = v.truthy();
            cx.fib.stack.truncate(len - 1);
            Vm::frame(cx.fib).flag = t;
            return FALL;
        }
    }
    slow(cx, pc, 5, 0)
}




// ---- Number runs (aot-gen `Virt`): the values stay in Rust `f32` locals; each speculation is checked where it is made. ----

/// The flag register (what `op_jz` / `op_jnz` read): a body tests it in place.
#[inline(always)]
pub fn flag(fib: &mut Fiber) -> bool {
    Vm::frame(fib).flag
}

/// A back-edge (a backward jump to `t` from the instruction at `pc`) found the slice budget spent: the frame's pc is the
/// target, as `op_jmp_back` leaves it, and the body leaves so the loop yields.
#[cold]
#[inline(never)]
#[doc(hidden)]
pub fn spent_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize, t: usize) -> usize {
    set_pc(cx.fib, t);
    cx.leave(pc, Flow::Out(Ok(Step::Next)))
}

/// Store a number into local `i` that the run read as a number just before (`op_inc_local`'s store).
#[inline(always)]
pub fn put_num_local(fib: &mut Fiber, i: u32, n: f32) {
    if let Some(slot) = fib.local_mut(i as usize) {
        *slot = Value::Num(n);
    }
}

/// `op_aug_local`'s number case: the local and the eval register.
#[inline(always)]
pub fn aug_num_local(fib: &mut Fiber, i: u32, n: f32) {
    if let Some(slot) = fib.local_mut(i as usize) {
        *slot = Value::Num(n);
    }
    Vm::frame(fib).eval = Value::Num(n);
}

/// A number run's value onto the fiber's stack (the run ends, or a check failed).
#[inline(always)]
pub fn push_f32(fib: &mut Fiber, n: f32) {
    fib.stack.push(Value::Num(n));
}

/// Local `i` when it holds a number (what `op_get_local` would push).
#[inline(always)]
pub fn num_local(fib: &mut Fiber, i: u32) -> Option<f32> {
    match fib.local(i as usize) {
        Some(Value::Num(n)) => Some(*n),
        _ => None,
    }
}

/// Argument `i` when it holds a number (what `op_get_arg` would push).
#[inline(always)]
pub fn num_arg(fib: &mut Fiber, i: u32) -> Option<f32> {
    match fib.arg(i as usize) {
        Some(Value::Num(n)) => Some(*n),
        _ => None,
    }
}

/// SetVar of a number into local `i` when the slot holds a number or null (nothing to let go: `op_set_local` does the same
/// store); `false` leaves it to the interpreter.
#[inline(always)]
pub fn store_num_local(fib: &mut Fiber, i: u32, n: f32) -> bool {
    match fib.local_mut(i as usize) {
        Some(slot @ (Value::Num(_) | Value::Null)) => {
            *slot = Value::Num(n);
            true
        }
        _ => false,
    }
}

/// Test of a number: its truth into the flag register (what `op_test` does with it).
#[inline(always)]
pub fn set_flag_num(fib: &mut Fiber, n: f32) {
    Vm::frame(fib).flag = Value::Num(n).truthy();
}

/// A number run's check failed at `pc` (its values are already back on the stack): the instruction is interpreted, then the
/// body goes on at the frame's pc. [`LEAVE`] or the pc to go to.
#[cold]
#[inline(never)]
#[doc(hidden)]
pub fn deopt_impl<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    set_pc(cx.fib, pc);
    let proc = Vm::frame(cx.fib).proc.0;
    bump(&mut cx.vm.aot.deopts, proc);
    fallback_impl(cx, pc)
}


// ---- One copy of the helpers per host (aot-6, `runtime/docs/aot.md` "Building"). ----
//
// The bodies are generic over the host and built in eight shard crates. Rust (stable, optimised) does not reuse another crate's
// copy of a generic function, so each shard compiled its own copy of every helper it called (`xk` with the interpreter's op
// inlined, the field and cheap helpers): at width 300 about 40-60 s of each shard's code generation. The helpers are now
// instantiated once per host, in the crate that names the host ([`aot_ops!`] in a `static`), and the bodies call them through
// that table: the functions below are the bodies' names for them, each one load and an indirect call.

/// A host that generated bodies run on: its table of helper instances ([`aot_ops!`]).
pub trait AotHost: Host + Sized + 'static {
    fn aot_ops() -> &'static Ops<Self>;
}

pub type Op<H> = for<'a, 'b> fn(&'b mut Cx<'a, H>, usize) -> usize;
pub type OpI<H> = for<'a, 'b> fn(&'b mut Cx<'a, H>, usize, u32) -> usize;
pub type OpW<H> = for<'a, 'b> fn(&'b mut Cx<'a, H>, usize, u16) -> usize;
pub type OpF<H> = for<'a, 'b> fn(&'b mut Cx<'a, H>, usize, f32) -> usize;
pub type OpT<H> = for<'a, 'b> fn(&'b mut Cx<'a, H>, usize, usize) -> usize;
pub type OpS<H> = for<'a, 'b> fn(&'b mut Cx<'a, H>, usize, u32, u32) -> usize;

/// The out-of-line helpers for one host: `xk` by `K * 4 + T`, the field helpers by `R * 4 + (K - 13)` and `R * 3 + (K - 17)`.
pub struct Ops<H: 'static> {
    pub xk: [Op<H>; 224],
    pub field_get: [OpS<H>; 16],
    pub field_set: [OpS<H>; 12],
    pub fallback: Op<H>,
    pub nop: Op<H>,
    pub line: Op<H>,
    pub get_local: OpI<H>,
    pub get_arg: OpI<H>,
    pub set_local: OpI<H>,
    pub push_num: OpF<H>,
    pub push_null: Op<H>,
    pub not: Op<H>,
    pub cmp: OpW<H>,
    pub arith: OpW<H>,
    pub test: Op<H>,
    pub spent: OpT<H>,
    pub deopt: Op<H>,
}

/// The helper table of host type `$H`, for a `static` in the crate that defines the host:
/// `impl AotHost for World { fn aot_ops() -> &'static Ops<World> { static OPS: Ops<World> = aot_ops!(World); &OPS } }`.
#[macro_export]
macro_rules! aot_ops {
    ($H:ty) => {
        $crate::aot::Ops::<$H> {
            xk: [
            $crate::aot::xk_impl::<$H, 0, 0>, $crate::aot::xk_impl::<$H, 0, 1>, $crate::aot::xk_impl::<$H, 0, 2>, $crate::aot::xk_impl::<$H, 0, 3>,
            $crate::aot::xk_impl::<$H, 1, 0>, $crate::aot::xk_impl::<$H, 1, 1>, $crate::aot::xk_impl::<$H, 1, 2>, $crate::aot::xk_impl::<$H, 1, 3>,
            $crate::aot::xk_impl::<$H, 2, 0>, $crate::aot::xk_impl::<$H, 2, 1>, $crate::aot::xk_impl::<$H, 2, 2>, $crate::aot::xk_impl::<$H, 2, 3>,
            $crate::aot::xk_impl::<$H, 3, 0>, $crate::aot::xk_impl::<$H, 3, 1>, $crate::aot::xk_impl::<$H, 3, 2>, $crate::aot::xk_impl::<$H, 3, 3>,
            $crate::aot::xk_impl::<$H, 4, 0>, $crate::aot::xk_impl::<$H, 4, 1>, $crate::aot::xk_impl::<$H, 4, 2>, $crate::aot::xk_impl::<$H, 4, 3>,
            $crate::aot::xk_impl::<$H, 5, 0>, $crate::aot::xk_impl::<$H, 5, 1>, $crate::aot::xk_impl::<$H, 5, 2>, $crate::aot::xk_impl::<$H, 5, 3>,
            $crate::aot::xk_impl::<$H, 6, 0>, $crate::aot::xk_impl::<$H, 6, 1>, $crate::aot::xk_impl::<$H, 6, 2>, $crate::aot::xk_impl::<$H, 6, 3>,
            $crate::aot::xk_impl::<$H, 7, 0>, $crate::aot::xk_impl::<$H, 7, 1>, $crate::aot::xk_impl::<$H, 7, 2>, $crate::aot::xk_impl::<$H, 7, 3>,
            $crate::aot::xk_impl::<$H, 8, 0>, $crate::aot::xk_impl::<$H, 8, 1>, $crate::aot::xk_impl::<$H, 8, 2>, $crate::aot::xk_impl::<$H, 8, 3>,
            $crate::aot::xk_impl::<$H, 9, 0>, $crate::aot::xk_impl::<$H, 9, 1>, $crate::aot::xk_impl::<$H, 9, 2>, $crate::aot::xk_impl::<$H, 9, 3>,
            $crate::aot::xk_impl::<$H, 10, 0>, $crate::aot::xk_impl::<$H, 10, 1>, $crate::aot::xk_impl::<$H, 10, 2>, $crate::aot::xk_impl::<$H, 10, 3>,
            $crate::aot::xk_impl::<$H, 11, 0>, $crate::aot::xk_impl::<$H, 11, 1>, $crate::aot::xk_impl::<$H, 11, 2>, $crate::aot::xk_impl::<$H, 11, 3>,
            $crate::aot::xk_impl::<$H, 12, 0>, $crate::aot::xk_impl::<$H, 12, 1>, $crate::aot::xk_impl::<$H, 12, 2>, $crate::aot::xk_impl::<$H, 12, 3>,
            $crate::aot::xk_impl::<$H, 13, 0>, $crate::aot::xk_impl::<$H, 13, 1>, $crate::aot::xk_impl::<$H, 13, 2>, $crate::aot::xk_impl::<$H, 13, 3>,
            $crate::aot::xk_impl::<$H, 14, 0>, $crate::aot::xk_impl::<$H, 14, 1>, $crate::aot::xk_impl::<$H, 14, 2>, $crate::aot::xk_impl::<$H, 14, 3>,
            $crate::aot::xk_impl::<$H, 15, 0>, $crate::aot::xk_impl::<$H, 15, 1>, $crate::aot::xk_impl::<$H, 15, 2>, $crate::aot::xk_impl::<$H, 15, 3>,
            $crate::aot::xk_impl::<$H, 16, 0>, $crate::aot::xk_impl::<$H, 16, 1>, $crate::aot::xk_impl::<$H, 16, 2>, $crate::aot::xk_impl::<$H, 16, 3>,
            $crate::aot::xk_impl::<$H, 17, 0>, $crate::aot::xk_impl::<$H, 17, 1>, $crate::aot::xk_impl::<$H, 17, 2>, $crate::aot::xk_impl::<$H, 17, 3>,
            $crate::aot::xk_impl::<$H, 18, 0>, $crate::aot::xk_impl::<$H, 18, 1>, $crate::aot::xk_impl::<$H, 18, 2>, $crate::aot::xk_impl::<$H, 18, 3>,
            $crate::aot::xk_impl::<$H, 19, 0>, $crate::aot::xk_impl::<$H, 19, 1>, $crate::aot::xk_impl::<$H, 19, 2>, $crate::aot::xk_impl::<$H, 19, 3>,
            $crate::aot::xk_impl::<$H, 20, 0>, $crate::aot::xk_impl::<$H, 20, 1>, $crate::aot::xk_impl::<$H, 20, 2>, $crate::aot::xk_impl::<$H, 20, 3>,
            $crate::aot::xk_impl::<$H, 21, 0>, $crate::aot::xk_impl::<$H, 21, 1>, $crate::aot::xk_impl::<$H, 21, 2>, $crate::aot::xk_impl::<$H, 21, 3>,
            $crate::aot::xk_impl::<$H, 22, 0>, $crate::aot::xk_impl::<$H, 22, 1>, $crate::aot::xk_impl::<$H, 22, 2>, $crate::aot::xk_impl::<$H, 22, 3>,
            $crate::aot::xk_impl::<$H, 23, 0>, $crate::aot::xk_impl::<$H, 23, 1>, $crate::aot::xk_impl::<$H, 23, 2>, $crate::aot::xk_impl::<$H, 23, 3>,
            $crate::aot::xk_impl::<$H, 24, 0>, $crate::aot::xk_impl::<$H, 24, 1>, $crate::aot::xk_impl::<$H, 24, 2>, $crate::aot::xk_impl::<$H, 24, 3>,
            $crate::aot::xk_impl::<$H, 25, 0>, $crate::aot::xk_impl::<$H, 25, 1>, $crate::aot::xk_impl::<$H, 25, 2>, $crate::aot::xk_impl::<$H, 25, 3>,
            $crate::aot::xk_impl::<$H, 26, 0>, $crate::aot::xk_impl::<$H, 26, 1>, $crate::aot::xk_impl::<$H, 26, 2>, $crate::aot::xk_impl::<$H, 26, 3>,
            $crate::aot::xk_impl::<$H, 27, 0>, $crate::aot::xk_impl::<$H, 27, 1>, $crate::aot::xk_impl::<$H, 27, 2>, $crate::aot::xk_impl::<$H, 27, 3>,
            $crate::aot::xk_impl::<$H, 28, 0>, $crate::aot::xk_impl::<$H, 28, 1>, $crate::aot::xk_impl::<$H, 28, 2>, $crate::aot::xk_impl::<$H, 28, 3>,
            $crate::aot::xk_impl::<$H, 29, 0>, $crate::aot::xk_impl::<$H, 29, 1>, $crate::aot::xk_impl::<$H, 29, 2>, $crate::aot::xk_impl::<$H, 29, 3>,
            $crate::aot::xk_impl::<$H, 30, 0>, $crate::aot::xk_impl::<$H, 30, 1>, $crate::aot::xk_impl::<$H, 30, 2>, $crate::aot::xk_impl::<$H, 30, 3>,
            $crate::aot::xk_impl::<$H, 31, 0>, $crate::aot::xk_impl::<$H, 31, 1>, $crate::aot::xk_impl::<$H, 31, 2>, $crate::aot::xk_impl::<$H, 31, 3>,
            $crate::aot::xk_impl::<$H, 32, 0>, $crate::aot::xk_impl::<$H, 32, 1>, $crate::aot::xk_impl::<$H, 32, 2>, $crate::aot::xk_impl::<$H, 32, 3>,
            $crate::aot::xk_impl::<$H, 33, 0>, $crate::aot::xk_impl::<$H, 33, 1>, $crate::aot::xk_impl::<$H, 33, 2>, $crate::aot::xk_impl::<$H, 33, 3>,
            $crate::aot::xk_impl::<$H, 34, 0>, $crate::aot::xk_impl::<$H, 34, 1>, $crate::aot::xk_impl::<$H, 34, 2>, $crate::aot::xk_impl::<$H, 34, 3>,
            $crate::aot::xk_impl::<$H, 35, 0>, $crate::aot::xk_impl::<$H, 35, 1>, $crate::aot::xk_impl::<$H, 35, 2>, $crate::aot::xk_impl::<$H, 35, 3>,
            $crate::aot::xk_impl::<$H, 36, 0>, $crate::aot::xk_impl::<$H, 36, 1>, $crate::aot::xk_impl::<$H, 36, 2>, $crate::aot::xk_impl::<$H, 36, 3>,
            $crate::aot::xk_impl::<$H, 37, 0>, $crate::aot::xk_impl::<$H, 37, 1>, $crate::aot::xk_impl::<$H, 37, 2>, $crate::aot::xk_impl::<$H, 37, 3>,
            $crate::aot::xk_impl::<$H, 38, 0>, $crate::aot::xk_impl::<$H, 38, 1>, $crate::aot::xk_impl::<$H, 38, 2>, $crate::aot::xk_impl::<$H, 38, 3>,
            $crate::aot::xk_impl::<$H, 39, 0>, $crate::aot::xk_impl::<$H, 39, 1>, $crate::aot::xk_impl::<$H, 39, 2>, $crate::aot::xk_impl::<$H, 39, 3>,
            $crate::aot::xk_impl::<$H, 40, 0>, $crate::aot::xk_impl::<$H, 40, 1>, $crate::aot::xk_impl::<$H, 40, 2>, $crate::aot::xk_impl::<$H, 40, 3>,
            $crate::aot::xk_impl::<$H, 41, 0>, $crate::aot::xk_impl::<$H, 41, 1>, $crate::aot::xk_impl::<$H, 41, 2>, $crate::aot::xk_impl::<$H, 41, 3>,
            $crate::aot::xk_impl::<$H, 42, 0>, $crate::aot::xk_impl::<$H, 42, 1>, $crate::aot::xk_impl::<$H, 42, 2>, $crate::aot::xk_impl::<$H, 42, 3>,
            $crate::aot::xk_impl::<$H, 43, 0>, $crate::aot::xk_impl::<$H, 43, 1>, $crate::aot::xk_impl::<$H, 43, 2>, $crate::aot::xk_impl::<$H, 43, 3>,
            $crate::aot::xk_impl::<$H, 44, 0>, $crate::aot::xk_impl::<$H, 44, 1>, $crate::aot::xk_impl::<$H, 44, 2>, $crate::aot::xk_impl::<$H, 44, 3>,
            $crate::aot::xk_impl::<$H, 45, 0>, $crate::aot::xk_impl::<$H, 45, 1>, $crate::aot::xk_impl::<$H, 45, 2>, $crate::aot::xk_impl::<$H, 45, 3>,
            $crate::aot::xk_impl::<$H, 46, 0>, $crate::aot::xk_impl::<$H, 46, 1>, $crate::aot::xk_impl::<$H, 46, 2>, $crate::aot::xk_impl::<$H, 46, 3>,
            $crate::aot::xk_impl::<$H, 47, 0>, $crate::aot::xk_impl::<$H, 47, 1>, $crate::aot::xk_impl::<$H, 47, 2>, $crate::aot::xk_impl::<$H, 47, 3>,
            $crate::aot::xk_impl::<$H, 48, 0>, $crate::aot::xk_impl::<$H, 48, 1>, $crate::aot::xk_impl::<$H, 48, 2>, $crate::aot::xk_impl::<$H, 48, 3>,
            $crate::aot::xk_impl::<$H, 49, 0>, $crate::aot::xk_impl::<$H, 49, 1>, $crate::aot::xk_impl::<$H, 49, 2>, $crate::aot::xk_impl::<$H, 49, 3>,
            $crate::aot::xk_impl::<$H, 50, 0>, $crate::aot::xk_impl::<$H, 50, 1>, $crate::aot::xk_impl::<$H, 50, 2>, $crate::aot::xk_impl::<$H, 50, 3>,
            $crate::aot::xk_impl::<$H, 51, 0>, $crate::aot::xk_impl::<$H, 51, 1>, $crate::aot::xk_impl::<$H, 51, 2>, $crate::aot::xk_impl::<$H, 51, 3>,
            $crate::aot::xk_impl::<$H, 52, 0>, $crate::aot::xk_impl::<$H, 52, 1>, $crate::aot::xk_impl::<$H, 52, 2>, $crate::aot::xk_impl::<$H, 52, 3>,
            $crate::aot::xk_impl::<$H, 53, 0>, $crate::aot::xk_impl::<$H, 53, 1>, $crate::aot::xk_impl::<$H, 53, 2>, $crate::aot::xk_impl::<$H, 53, 3>,
            $crate::aot::xk_impl::<$H, 54, 0>, $crate::aot::xk_impl::<$H, 54, 1>, $crate::aot::xk_impl::<$H, 54, 2>, $crate::aot::xk_impl::<$H, 54, 3>,
            $crate::aot::xk_impl::<$H, 55, 0>, $crate::aot::xk_impl::<$H, 55, 1>, $crate::aot::xk_impl::<$H, 55, 2>, $crate::aot::xk_impl::<$H, 55, 3>
            ],
            field_get: [
            $crate::aot::field_get_impl::<$H, 0, 13>, $crate::aot::field_get_impl::<$H, 0, 14>, $crate::aot::field_get_impl::<$H, 0, 15>, $crate::aot::field_get_impl::<$H, 0, 16>,
            $crate::aot::field_get_impl::<$H, 1, 13>, $crate::aot::field_get_impl::<$H, 1, 14>, $crate::aot::field_get_impl::<$H, 1, 15>, $crate::aot::field_get_impl::<$H, 1, 16>,
            $crate::aot::field_get_impl::<$H, 2, 13>, $crate::aot::field_get_impl::<$H, 2, 14>, $crate::aot::field_get_impl::<$H, 2, 15>, $crate::aot::field_get_impl::<$H, 2, 16>,
            $crate::aot::field_get_impl::<$H, 3, 13>, $crate::aot::field_get_impl::<$H, 3, 14>, $crate::aot::field_get_impl::<$H, 3, 15>, $crate::aot::field_get_impl::<$H, 3, 16>
            ],
            field_set: [
            $crate::aot::field_set_impl::<$H, 0, 17>, $crate::aot::field_set_impl::<$H, 0, 18>, $crate::aot::field_set_impl::<$H, 0, 19>,
            $crate::aot::field_set_impl::<$H, 1, 17>, $crate::aot::field_set_impl::<$H, 1, 18>, $crate::aot::field_set_impl::<$H, 1, 19>,
            $crate::aot::field_set_impl::<$H, 2, 17>, $crate::aot::field_set_impl::<$H, 2, 18>, $crate::aot::field_set_impl::<$H, 2, 19>,
            $crate::aot::field_set_impl::<$H, 3, 17>, $crate::aot::field_set_impl::<$H, 3, 18>, $crate::aot::field_set_impl::<$H, 3, 19>
            ],
            fallback: $crate::aot::fallback_impl::<$H>,
            nop: $crate::aot::nop_impl::<$H>,
            line: $crate::aot::line_impl::<$H>,
            get_local: $crate::aot::get_local_impl::<$H>,
            get_arg: $crate::aot::get_arg_impl::<$H>,
            set_local: $crate::aot::set_local_impl::<$H>,
            push_num: $crate::aot::push_num_impl::<$H>,
            push_null: $crate::aot::push_null_impl::<$H>,
            not: $crate::aot::not_impl::<$H>,
            cmp: $crate::aot::cmp_impl::<$H>,
            arith: $crate::aot::arith_impl::<$H>,
            test: $crate::aot::test_impl::<$H>,
            spent: $crate::aot::spent_impl::<$H>,
            deopt: $crate::aot::deopt_impl::<$H>,
        }
    };
}

#[inline(always)]
pub fn xk<H: AotHost, const K: u8, const T: u8>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    (H::aot_ops().xk[K as usize * 4 + T as usize])(cx, pc)
}
#[inline(always)]
pub fn field_get<H: AotHost, const R: u8, const K: u8>(cx: &mut Cx<'_, H>, pc: usize, i: u32, slot: u32) -> usize {
    (H::aot_ops().field_get[R as usize * 4 + (K as usize - 13)])(cx, pc, i, slot)
}
#[inline(always)]
pub fn field_set<H: AotHost, const R: u8, const K: u8>(cx: &mut Cx<'_, H>, pc: usize, i: u32, slot: u32) -> usize {
    (H::aot_ops().field_set[R as usize * 3 + (K as usize - 17)])(cx, pc, i, slot)
}
#[inline(always)]
pub fn fallback<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    (H::aot_ops().fallback)(cx, pc)
}
#[inline(always)]
pub fn deopt<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    (H::aot_ops().deopt)(cx, pc)
}
#[inline(always)]
pub fn spent<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize, t: usize) -> usize {
    (H::aot_ops().spent)(cx, pc, t)
}

// ---- The cheap ops, in place (aot-7, `runtime/docs/aot.md` "Inline ops"). ----
//
// The bodies call these by name and each is `#[inline(always)]`, so its common case is written into the body: what the op's
// method does for those values, the frame read in place, the operands constants, no call. Nothing a common case does can make
// a reclaim pass due (no count reaches zero and nothing held is let go: it moves nulls, numbers, texts and handles, and the
// value stack does not count what it holds), so no check follows, as after a number run. Any other case (a deleted object, a
// store that lets a reference go, a slot past the end, an empty stack) calls the op's helper through the table, which runs the
// op's method and the check: the behaviour stays the method's.

/// Shorten the value stack by one when its top holds nothing to drop (null, a number, an object or list handle).
#[inline(always)]
fn drop_plain_top(fib: &mut Fiber, len: usize) {
    debug_assert!(len == fib.stack.len() && matches!(fib.stack[len - 1], Value::Null | Value::Num(_) | Value::Obj(_) | Value::List(_)));
    // SAFETY: `len` is the stack's length and its last value has no drop glue (null, a number, a `Copy` handle), so the
    // shorter length is what `pop` and dropping the value would leave.
    unsafe { fib.stack.set_len(len - 1) }
}

/// What `op_get_local`, `op_get_arg`, `op_get_src` and `op_get_global` push for the value a slot holds (`Vm::live`: an
/// object not deleted); `None`: the helper's path (a deleted object reads as null there, a missing slot as null).
#[inline(always)]
fn plain_read<H: Host>(host: &H, v: Option<&Value>) -> Option<Value> {
    match v {
        Some(Value::Num(n)) => Some(Value::Num(*n)),
        Some(Value::Null) => Some(Value::Null),
        Some(Value::Obj(o)) if !host.is_deleted(*o) => Some(Value::Obj(*o)),
        Some(Value::List(l)) => Some(Value::List(*l)),
        Some(Value::Str(s)) => Some(Value::Str(s.clone())),
        _ => None,
    }
}

/// `Value::truthy` of a value with no drop glue; `None` for text and the other kinds (the helper's path).
#[inline(always)]
fn plain_truth(v: &Value) -> Option<bool> {
    match v {
        Value::Null => Some(false),
        Value::Num(n) => Some(*n != 0.0),
        Value::Obj(_) | Value::List(_) => Some(true),
        _ => None,
    }
}

/// The top of the value stack above the running frame's base, with the stack's length.
#[inline(always)]
fn top(fib: &mut Fiber) -> Option<(&Value, usize)> {
    let base = Vm::frame(fib).base;
    let len = fib.stack.len();
    (len > base).then(|| (&fib.stack[len - 1], len))
}

/// `Nop` (the code's last one: the others are not emitted).
#[inline(always)]
pub fn nop<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    (H::aot_ops().nop)(cx, pc)
}

/// `Line` (`op_line`, `Vm::statement_boundary`): a pass becomes due only when the zero table has entries or this frame may have
/// let go of something the last pass kept for it; then, and when a pass is due already, the helper marks it and runs it.
#[inline(always)]
pub fn line<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    let deep = cx.fib.frames.len() <= cx.vm.kept_depth;
    let rc = &cx.host.lists().rc;
    if deep || rc.due || !rc.zero.is_empty() {
        return (H::aot_ops().line)(cx, pc);
    }
    FALL
}

#[inline(always)]
pub fn get_local<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize, i: u32) -> usize {
    match plain_read(&*cx.host, cx.fib.local(i as usize)) {
        Some(v) => {
            cx.fib.stack.push(v);
            FALL
        }
        None => (H::aot_ops().get_local)(cx, pc, i),
    }
}

#[inline(always)]
pub fn get_arg<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize, i: u32) -> usize {
    match plain_read(&*cx.host, cx.fib.arg(i as usize)) {
        Some(v) => {
            cx.fib.stack.push(v);
            FALL
        }
        None => (H::aot_ops().get_arg)(cx, pc, i),
    }
}

/// `src` (decoded `GetSrc`, tag 7).
#[inline(always)]
pub fn get_src<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    match plain_read(&*cx.host, Some(&Vm::frame(cx.fib).src)) {
        Some(v) => {
            cx.fib.stack.push(v);
            FALL
        }
        None => xk::<H, 7, 0>(cx, pc),
    }
}

/// A global (decoded `GetGlobal`, tag 8): its index is an image id, read from the decoded form.
#[inline(always)]
pub fn get_global<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    if let Some(Fast::GetGlobal(g)) = cx.fast.get(pc) {
        if let Some(v) = plain_read(&*cx.host, cx.vm.globals.get(*g as usize)) {
            cx.fib.stack.push(v);
            return FALL;
        }
    }
    xk::<H, 8, 0>(cx, pc)
}

/// A text constant (decoded `PushStr`, tag 27): its string is an image id, read from the decoded form.
#[inline(always)]
pub fn push_str<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    if let Some(Fast::PushStr(s)) = cx.fast.get(pc) {
        let t = cx.vm.str_value(*s);
        cx.fib.stack.push(Value::Str(t));
        return FALL;
    }
    xk::<H, 27, 0>(cx, pc)
}

/// SetVar of a local: null or a number over null or a number (`store_var` lets nothing go and moves no register for those).
#[inline(always)]
pub fn set_local<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize, i: u32) -> usize {
    if let Some((v, len)) = top(cx.fib) {
        let v = match v {
            Value::Null => Some(Value::Null),
            Value::Num(n) => Some(Value::Num(*n)),
            _ => None,
        };
        if let Some(v) = v {
            if matches!(cx.fib.local(i as usize), Some(Value::Num(_) | Value::Null)) {
                infer_note!(cx.host, crate::infercheck::Place::Local(Vm::frame(cx.fib).proc, i), &v);
                if let Some(slot) = cx.fib.local_mut(i as usize) {
                    *slot = v;
                }
                drop_plain_top(cx.fib, len);
                return FALL;
            }
        }
    }
    (H::aot_ops().set_local)(cx, pc, i)
}

#[inline(always)]
pub fn push_num<H: AotHost>(cx: &mut Cx<'_, H>, _pc: usize, n: f32) -> usize {
    cx.fib.stack.push(Value::Num(n));
    FALL
}

#[inline(always)]
pub fn push_null<H: AotHost>(cx: &mut Cx<'_, H>, _pc: usize) -> usize {
    cx.fib.stack.push(Value::Null);
    FALL
}

/// `Test`: the top's truth into the flag register.
#[inline(always)]
pub fn test<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    if let Some((v, len)) = top(cx.fib) {
        if let Some(t) = plain_truth(v) {
            drop_plain_top(cx.fib, len);
            Vm::frame(cx.fib).flag = t;
            return FALL;
        }
    }
    (H::aot_ops().test)(cx, pc)
}

/// `Not`: the top's falsity replaces it.
#[inline(always)]
pub fn not<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    if let Some((v, len)) = top(cx.fib) {
        if let Some(t) = plain_truth(v) {
            cx.fib.stack[len - 1] = Value::bool(!t);
            return FALL;
        }
    }
    (H::aot_ops().not)(cx, pc)
}

/// `IsNull` (tag 29): whether the top is null replaces it.
#[inline(always)]
pub fn is_null<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    if let Some((v, len)) = top(cx.fib) {
        if plain_truth(v).is_some() {
            let r = matches!(v, Value::Null);
            cx.fib.stack[len - 1] = Value::bool(r);
            return FALL;
        }
    }
    xk::<H, 29, 0>(cx, pc)
}

/// `Pop` (tag 34) of a value that is no object or list (`op_pop` lets an object or list go: the helper).
#[inline(always)]
pub fn pop<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize) -> usize {
    if let Some((v, len)) = top(cx.fib) {
        if matches!(v, Value::Null | Value::Num(_)) {
            drop_plain_top(cx.fib, len);
            return FALL;
        }
    }
    xk::<H, 34, 0>(cx, pc)
}

/// `JmpOr` (`OR`: a true top jumps to `t` and stays, a false one is dropped) and `JmpAnd` (`AND`: the reverse); `OR` is
/// `jump_if` true. [`FALL`] or `t`; the helper (tags 30, 31) for text and the other kinds.
#[inline(always)]
pub fn jmp_or_and<H: AotHost, const OR: bool>(cx: &mut Cx<'_, H>, pc: usize, t: usize) -> usize {
    if let Some((v, len)) = top(cx.fib) {
        if let Some(b) = plain_truth(v) {
            if b == OR {
                return t;
            }
            drop_plain_top(cx.fib, len);
            return FALL;
        }
    }
    if OR { xk::<H, 30, 2>(cx, pc) } else { xk::<H, 31, 2>(cx, pc) }
}

/// Tlt..Tge of two numbers on top: the boolean replaces them.
#[inline(always)]
pub fn cmp<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize, op: u16) -> usize {
    let len = cx.fib.stack.len();
    if len >= Vm::frame(cx.fib).base + 2 {
        if let [Value::Num(x), Value::Num(y)] = &cx.fib.stack[len - 2..] {
            let r = Vm::cmp_num(op, *x, *y);
            cx.fib.stack[len - 2] = Value::bool(r);
            drop_plain_top(cx.fib, len);
            return FALL;
        }
    }
    (H::aot_ops().cmp)(cx, pc, op)
}

/// Add..Bxor of two numbers on top: the result replaces them.
#[inline(always)]
pub fn arith<H: AotHost>(cx: &mut Cx<'_, H>, pc: usize, op: u16) -> usize {
    let len = cx.fib.stack.len();
    if len >= Vm::frame(cx.fib).base + 2 {
        if let [Value::Num(x), Value::Num(y)] = &cx.fib.stack[len - 2..] {
            if let Some(r) = Vm::arith_num(op, *x, *y) {
                cx.fib.stack[len - 2] = Value::Num(r);
                drop_plain_top(cx.fib, len);
                return FALL;
            }
        }
    }
    (H::aot_ops().arith)(cx, pc, op)
}

// ---- The operand stack in Rust locals (aot-7, `runtime/docs/aot.md` "Values in Rust locals"). ----
//
// Inside an arm the generator keeps the values the interpreter would push in Rust locals (`aot-gen` `Virt`): a read makes the
// value the op would push, an op that consumes it takes it, and anything that can look at the fiber's stack (an op run through
// a helper, a reclaim pass, a check that fails) first gets the values pushed in order, so every place the interpreter can
// observe holds what it would hold. The frame itself is written as each op writes it (locals, flag, eval), never later.

/// What `op_get_local` pushes for local `i`.
#[inline(always)]
pub fn read_local<H: Host>(cx: &mut Cx<'_, H>, i: u32) -> Value {
    match cx.fib.local(i as usize) {
        Some(Value::Num(n)) => Value::Num(*n),
        Some(Value::Obj(o)) => {
            let o = *o;
            if cx.host.is_deleted(o) { Value::Null } else { Value::Obj(o) }
        }
        Some(v) => v.clone(),
        None => Value::Null,
    }
}

/// What `op_get_arg` pushes for argument `i`.
#[inline(always)]
pub fn read_arg<H: Host>(cx: &mut Cx<'_, H>, i: u32) -> Value {
    match cx.fib.arg(i as usize) {
        Some(Value::Num(n)) => Value::Num(*n),
        Some(Value::Obj(o)) => {
            let o = *o;
            if cx.host.is_deleted(o) { Value::Null } else { Value::Obj(o) }
        }
        Some(v) => v.clone(),
        None => Value::Null,
    }
}

/// What `op_get_src` pushes.
#[inline(always)]
pub fn read_src<H: Host>(cx: &mut Cx<'_, H>) -> Value {
    match &Vm::frame(cx.fib).src {
        Value::Obj(o) => {
            let o = *o;
            if cx.host.is_deleted(o) { Value::Null } else { Value::Obj(o) }
        }
        v => v.clone(),
    }
}

/// What `op_get_global` pushes for the `GetGlobal` at `pc`. The global's index is an image id, read from the decoded form (a
/// body serves every proc of its shape, in any image); `None` when the form is not that (the body interprets the op).
#[inline(always)]
pub fn read_global<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> Option<Value> {
    let Some(Fast::GetGlobal(g)) = cx.fast.get(pc) else { return None };
    Some(match cx.vm.globals.get(*g as usize) {
        Some(Value::Num(n)) => Value::Num(*n),
        Some(Value::Obj(o)) => {
            let o = *o;
            if cx.host.is_deleted(o) { Value::Null } else { Value::Obj(o) }
        }
        Some(v) => v.clone(),
        None => Value::Null,
    })
}

/// A `GetGlobal` at `pc` of a global the type table proves holds only numbers or null (aot-8): the number, or `None` when it
/// holds anything else (the body interprets the op).
#[inline(always)]
pub fn global_num<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> Option<f32> {
    let Some(Fast::GetGlobal(g)) = cx.fast.get(pc) else { return None };
    match cx.vm.globals.get(*g as usize) {
        Some(Value::Num(n)) => Some(*n),
        _ => None,
    }
}

/// What `op_push_str` pushes for the `PushStr` at `pc` (the string is an image id, read from the decoded form, as for globals).
#[inline(always)]
pub fn text<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> Option<Value> {
    let Some(Fast::PushStr(s)) = cx.fast.get(pc) else { return None };
    let s = *s;
    Some(Value::Str(cx.vm.str_value(s)))
}

/// `op_set_local` with the value in hand: null or a number over null or a number is a plain store; anything else is
/// `store_var` (which may let the old value go: the caller checks for a due pass after it).
#[inline(always)]
pub fn store_local<H: Host>(cx: &mut Cx<'_, H>, i: u32, v: Value) {
    if matches!(v, Value::Null | Value::Num(_)) && matches!(cx.fib.local(i as usize), Some(Value::Num(_) | Value::Null)) {
        infer_note!(cx.host, crate::infercheck::Place::Local(Vm::frame(cx.fib).proc, i), &v);
        if let Some(slot) = cx.fib.local_mut(i as usize) {
            *slot = v;
        }
        return;
    }
    store_local_slow(cx.vm, cx.host, cx.fib, i, v);
}

#[inline(never)]
fn store_local_slow<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, i: u32, v: Value) {
    vm.store_var(host, fib, false, i as usize, v);
}

/// `op_pop` with the value in hand: an object or list is let go (the caller checks for a due pass after it).
#[inline(always)]
pub fn discard<H: Host>(cx: &mut Cx<'_, H>, v: Value) {
    if matches!(v, Value::Obj(_) | Value::List(_)) {
        let frame = cx.fib.frames.len().saturating_sub(1);
        cx.vm.let_go(cx.host, &v, frame);
    }
}

/// The interpreter's check before the next instruction, when the body holds no values: a due pass runs here. [`LEAVE`] when
/// it changed the frame on top, else [`FALL`].
#[inline(always)]
pub fn settle<H: Host>(cx: &mut Cx<'_, H>) -> usize {
    cx.post(FALL)
}

/// Whether a reclaim pass is due before the next instruction (the body holds values: it pushes them and goes back to the
/// dispatcher at the next instruction, whose fallback runs the pass as the loop would).
#[inline(always)]
pub fn pass_due<H: Host>(cx: &mut Cx<'_, H>) -> bool {
    cx.vm.nest == 0 && cx.host.lists().rc.due
}

/// `op_line` when the body holds values: `true` when it marked a pass due (the body pushes and goes back to the dispatcher).
#[inline(always)]
pub fn line_marks<H: Host>(cx: &mut Cx<'_, H>) -> bool {
    let deep = cx.fib.frames.len() <= cx.vm.kept_depth;
    let rc = &mut cx.host.lists().rc;
    if deep || !rc.zero.is_empty() {
        rc.due = true;
    }
    cx.vm.nest == 0 && rc.due
}

/// A value back onto the fiber's stack (the body's values are pushed before anything that can look at the stack).
#[inline(always)]
pub fn push_v(fib: &mut Fiber, v: Value) {
    fib.stack.push(v);
}

/// `Test` of a value in hand: its truth into the flag register, and for the body's jump.
#[inline(always)]
pub fn test_v(fib: &mut Fiber, v: Value) -> bool {
    let t = v.truthy();
    Vm::frame(fib).flag = t;
    t
}

/// `Test` of a number in hand.
#[inline(always)]
pub fn test_n(fib: &mut Fiber, n: f32) -> bool {
    let t = Value::Num(n).truthy();
    Vm::frame(fib).flag = t;
    t
}

/// The number a value is, when it is one (a number run reading a value in hand).
#[inline(always)]
pub fn as_num(v: &Value) -> Option<f32> {
    match v {
        Value::Num(n) => Some(*n),
        _ => None,
    }
}

/// What `Not` pushes for a value in hand, as a number.
#[inline(always)]
pub fn not_n(v: Value) -> f32 {
    if v.truthy() { 0.0 } else { 1.0 }
}

/// What `IsNull` pushes for a value in hand, as a number.
#[inline(always)]
pub fn null_n(v: Value) -> f32 {
    if v.is_null() { 1.0 } else { 0.0 }
}

/// The constant a `PushVal` of a type path, resource or other non-scalar pushes (aot-8, `Fast::PushConst`).
#[inline(always)]
pub fn const_value<H: Host>(cx: &mut Cx<'_, H>, pc: usize) -> Value {
    cx.vm.const_operand(&cx.code[pc])
}

/// `IsText` of a value in hand (aot-8).
#[inline(always)]
pub fn text_n(v: Value) -> f32 {
    if matches!(v, Value::Str(_)) { 1.0 } else { 0.0 }
}

/// `PushCache` in place (aot-8): nothing is let go.
#[inline(always)]
pub fn push_cache<H: Host>(cx: &mut Cx<'_, H>) {
    cx.vm.push_cache(cx.fib);
}

/// `PopCache` in place (aot-8): `false` on an empty save stack (the body interprets the op, which raises). The caller checks
/// for a due pass after it (the Cache register moved).
#[inline(always)]
pub fn pop_cache<H: Host>(cx: &mut Cx<'_, H>) -> bool {
    cx.vm.pop_cache(cx.host, cx.fib).is_ok()
}

/// `SetCacheJmpIfNull` of a value in hand (aot-8): `true` when the op jumps. The caller checks for a due pass after it.
#[inline(always)]
pub fn set_cache_v<H: Host>(cx: &mut Cx<'_, H>, v: Value, keep: bool) -> bool {
    cx.vm.set_cache_null(cx.host, cx.fib, v, keep)
}

/// A direct field read with the value in hand (what `field_get` pushes, aot-5): `None` when the receiver is not a live object
/// with that storage (the body interprets the op). The caller checks for a due pass after it (the Cache register moved).
#[inline(always)]
pub fn field_in_hand<H: Host, const R: u8>(cx: &mut Cx<'_, H>, i: u32, slot: u32) -> Option<Value> {
    let o = direct_recv::<H, R>(cx, i)?;
    let v = cx.host.slot_get(o, slot)?;
    if R != 3 {
        cx.vm.set_cache(cx.host, cx.fib, Value::Obj(o));
    }
    Some(Vm::live(cx.host, v))
}

/// A direct field read of a field the type table proves holds only numbers or null (aot-8): the number, or `None` (nothing
/// done) when the receiver is not a live object with that storage or the slot holds anything but a number (a null, or a
/// wrong table): the body interprets the op. The caller checks for a due pass after it (the Cache register moved).
#[inline(always)]
pub fn field_num<H: Host, const R: u8>(cx: &mut Cx<'_, H>, i: u32, slot: u32) -> Option<f32> {
    let o = direct_recv::<H, R>(cx, i)?;
    let Some(Value::Num(n)) = cx.host.slot_get(o, slot) else { return None };
    if R != 3 {
        cx.vm.set_cache(cx.host, cx.fib, Value::Obj(o));
    }
    Some(n)
}

/// A direct field write (what `field_set` does, aot-5) of the value in hand (aot-8): `Err` with the value, nothing done, when
/// the receiver is not a live object with that storage (the body pushes it and interprets the op). The caller checks for a
/// due pass after it (the slot's old value went, the Cache register moved).
#[inline(always)]
pub fn field_put<H: Host, const R: u8>(cx: &mut Cx<'_, H>, _pc: usize, i: u32, slot: u32, v: Value) -> Result<(), Value> {
    let Some(o) = direct_recv::<H, R>(cx, i) else { return Err(v) };
    infer_note!(cx.host, crate::infercheck::Place::Field(cx.host.type_of(o), field_name(cx, _pc)), &v);
    cx.host.slot_put(o, slot, v)?;
    if R != 3 {
        cx.vm.set_cache(cx.host, cx.fib, Value::Obj(o));
    }
    Ok(())
}

/// What a call between two native bodies costs, in parts (aot-10 spike, `runtime/docs/aot.md` "Native bodies"): the interpreter's
/// frame push and pop, argument copies into the frame, the pc write, the error check on return, and a lighter frame (slots
/// from a per-fiber bump region) for comparison. Needs a build of `runtime/bench/micro` (`AOT_BENCH_DMB`):
///   AOT_BENCH_DMB=data/aot/bench/conf.dmb cargo test --profile lane -p rustydream-bvm --lib call_cost -- --ignored --nocapture
#[cfg(test)]
mod call_cost {
    use super::*;
    use crate::conformance::MemHost;
    use crate::vm::{RetMode, Trap};
    use std::hint::black_box;
    use std::time::Instant;

    const N: u32 = 4_000_000;

    fn time(label: &str, mut f: impl FnMut(u32)) -> f64 {
        for i in 0..N / 8 {
            f(i);
        }
        // The best of five rounds (the machine is shared).
        let mut ns = f64::MAX;
        for _ in 0..5 {
            let t = Instant::now();
            for i in 0..N / 4 {
                f(i);
            }
            ns = ns.min(t.elapsed().as_nanos() as f64 / f64::from(N / 4));
        }
        eprintln!("call_cost: {label:<58} {ns:6.1} ns");
        ns
    }

    #[inline(never)]
    fn callee(x: f32) -> Result<Value, Trap> {
        if x < 0.0 {
            return Err(Trap::Runtime(String::from("negative")));
        }
        Ok(Value::Num(x))
    }

    #[inline(never)]
    fn callee_plain(x: f32) -> Value {
        Value::Num(x)
    }

    #[inline(never)]
    fn caller(x: f32) -> Result<Value, Trap> {
        let v = callee(x)?;
        Ok(v)
    }

    /// What a native body for `bench_f3(a, b, c) return a` would do: push its frame with the arguments in its slots, run, pop,
    /// give the value back; an error is a boxed trap.
    #[inline(never)]
    fn native_f3(vm: &mut Vm, host: &mut MemHost, fib: &mut Fiber, f3: ProcId, a: Value, b: Value, c: Value) -> Result<Value, Box<Trap>> {
        fib.stack.push(a);
        fib.stack.push(b);
        fib.stack.push(c);
        vm.push_frame_stack(host, fib, f3, Value::Null, Value::Null, 3, RetMode::Discard);
        Vm::frame(fib).pc = 1;
        let r = fib.arg(0).cloned().unwrap_or(Value::Null);
        if matches!(r, Value::Null) {
            return Err(Box::new(Trap::Runtime(String::from("null"))));
        }
        vm.do_return(host, fib, Some(r.clone())).map_err(Box::new)?;
        Ok(r)
    }

    /// The lighter frame: what the readers of a frame need (proc, pc, src, usr, where its slots start) and nothing else.
    struct Light {
        proc: ProcId,
        pc: u32,
        slots: u32,
        src: Value,
        usr: Value,
    }

    #[test]
    #[ignore]
    fn native_call_parts() {
        let Some(dmb) = std::env::var_os("AOT_BENCH_DMB") else {
            eprintln!("AOT_BENCH_DMB not set");
            return;
        };
        let image = Arc::new(rustydream_image::from_dmb::from_dmb(std::path::Path::new(&dmb)).expect("dmb"));
        let mut vm = Vm::new(image.clone());
        let mut host = MemHost::new(image);
        let f0 = vm.find_global_proc(b"bench_f0").expect("bench_f0");
        let f3 = vm.find_global_proc(b"bench_f3").expect("bench_f3");
        let outer = vm.find_global_proc(b"bench_call3").expect("bench_call3");
        let mut fib = Fiber::default();
        vm.push_frame(&mut host, &mut fib, outer, Value::Null, Value::Null, vec![Value::Num(1.0)], RetMode::Push);
        let (vm, host, fib) = (&mut vm, &mut host, &mut fib);
        eprintln!(
            "call_cost: sizes: Frame {} B, Value {} B, IterState {} B, Trap {} B",
            std::mem::size_of::<crate::vm::Frame>(),
            std::mem::size_of::<Value>(),
            std::mem::size_of::<crate::vm::IterState>(),
            std::mem::size_of::<Trap>()
        );
        time("frame push only (push_frame), popped by hand", |_| {
            let args = vm.take_vec();
            vm.push_frame(host, fib, f0, Value::Null, Value::Null, args, RetMode::Discard);
            black_box(fib.pop_frame());
        });
        // Build f3's defaults (the first call does).
        let args = vec![Value::Num(1.0), Value::Num(2.0), Value::Num(3.0)];
        vm.push_frame(host, fib, f3, Value::Null, Value::Null, args, RetMode::Discard);
        black_box(fib.pop_frame());
        time("  part: take_vec + recycle_vec", |_| {
            let v = vm.take_vec();
            vm.recycle_vec(black_box(v));
        });
        time("  part: locals copied from the proc's defaults and dropped", |_| {
            let d = vm.proc_defaults[f3.index()].as_ref().expect("built");
            let n = fib.slots.len();
            fib.slots.extend_from_slice(&d.locals);
            fib.slots.extend_from_slice(&d.params);
            black_box(&fib.slots);
            fib.slots.truncate(n);
        });
        time("  part: the frame clock (host.lists().rc.clock)", |_| {
            let rc = &mut host.lists().rc;
            rc.clock += 1;
            black_box(rc.clock);
        });
        time("  part: Frame pushed and popped", |i| {
            fib.frames.push(crate::vm::Frame {
                proc: f0,
                pc: 0,
                slots: 0,
                nlocals: 0,
                nargs: 0,
                passed: 0,
                flag: false,
                src: Value::Null,
                usr: Value::Null,
                dot: Value::Null,
                cache: Value::Null,
                cache_key: Value::Null,
                eval: Value::Null,
                base: i as usize,
                mode: RetMode::Discard,
                pushed_at: 0,
                cold: None,
            });
            black_box(fib.frames.pop());
        });
        let push_pop = time("frame push + pop, no arguments (push_frame/do_return)", |_| {
            vm.push_frame_stack(host, fib, f0, Value::Null, Value::Null, 0, RetMode::Discard);
            black_box(vm.do_return(host, fib, Some(Value::Num(1.0))).expect("ret"));
        });
        let with3 = time("frame push + pop, 3 number arguments from the stack (CallGlob)", |i| {
            fib.stack.push(Value::Num(i as f32));
            fib.stack.push(Value::Num(2.0));
            fib.stack.push(Value::Num(3.0));
            vm.push_frame_stack(host, fib, f3, Value::Null, Value::Null, 3, RetMode::Discard);
            black_box(vm.do_return(host, fib, Some(Value::Num(1.0))).expect("ret"));
        });
        eprintln!("call_cost: {:<58} {:6.1} ns", "  so the 3 argument copies", with3 - push_pop);
        // Where the 3-argument push + pop goes (aot-10 breakdown): the push alone (frame popped and dropped by hand), the
        // release walk alone, the rest of the return.
        let push3 = time("  part: push_frame_stack (3 args), popped + dropped by hand", |i| {
            fib.stack.push(Value::Num(i as f32));
            fib.stack.push(Value::Num(2.0));
            fib.stack.push(Value::Num(3.0));
            vm.push_frame_stack(host, fib, f3, Value::Null, Value::Null, 3, RetMode::Discard);
            black_box(fib.pop_frame());
        });
        let drop3 = time("  part: Frame popped + dropped (pop_frame)", |i| {
            fib.frames.push(crate::vm::Frame {
                proc: f3,
                pc: 0,
                slots: fib.slots.len() as u32,
                nlocals: 0,
                nargs: 0,
                passed: 0,
                flag: false,
                src: Value::Null,
                usr: Value::Null,
                dot: Value::Null,
                cache: Value::Null,
                cache_key: Value::Null,
                eval: Value::Null,
                base: i as usize,
                mode: RetMode::Discard,
                pushed_at: 0,
                cold: None,
            });
            black_box(fib.pop_frame());
        });
        let push_only = time("  part: push_frame_stack (3 args), frame + slots truncated in place", |i| {
            fib.stack.push(Value::Num(i as f32));
            fib.stack.push(Value::Num(2.0));
            fib.stack.push(Value::Num(3.0));
            let (top, ns) = (fib.frames.len(), fib.slots.len());
            vm.push_frame_stack(host, fib, f3, Value::Null, Value::Null, 3, RetMode::Discard);
            black_box(&fib.frames);
            fib.frames.truncate(top);
            fib.slots.truncate(ns);
        });
        let ended = time("  part: end_frame after a push (minus the push above)", |i| {
            fib.stack.push(Value::Num(i as f32));
            fib.stack.push(Value::Num(2.0));
            fib.stack.push(Value::Num(3.0));
            vm.push_frame_stack(host, fib, f3, Value::Null, Value::Null, 3, RetMode::Discard);
            black_box(matches!(vm.end_frame(host, fib, Some(Value::Num(1.0))), crate::vm::Ended::Gives(_)));
        }) - push_only;
        eprintln!("call_cost: {:<58} {:6.1} ns", "  so end_frame alone", ended);
        time("  part: Frame pushed, dropped in place (truncate)", |i| {
            let top = fib.frames.len();
            fib.frames.push(crate::vm::Frame {
                proc: f3,
                pc: 0,
                slots: 0,
                nlocals: 0,
                nargs: 0,
                passed: 0,
                flag: false,
                src: Value::Null,
                usr: Value::Null,
                dot: Value::Null,
                cache: Value::Null,
                cache_key: Value::Null,
                eval: Value::Null,
                base: i as usize,
                mode: RetMode::Discard,
                pushed_at: 0,
                cold: None,
            });
            black_box(&fib.frames);
            fib.frames.truncate(top);
        });
        {
            let mut lights: Vec<Light> = Vec::with_capacity(256);
            time("  part: Light frame pushed, dropped in place", |i| {
                lights.push(Light { proc: f3, pc: i, slots: 0, src: Value::Null, usr: Value::Null });
                black_box(&lights);
                lights.truncate(0);
            });
        }
        time("  part: args moved stack -> slots (drain)", |i| {
            fib.stack.push(Value::Num(i as f32));
            fib.stack.push(Value::Num(2.0));
            fib.stack.push(Value::Num(3.0));
            let n = fib.slots.len();
            let at = fib.stack.len() - 3;
            fib.slots.extend(fib.stack.drain(at..));
            black_box(&fib.slots);
            fib.slots.truncate(n);
        });
        fib.stack.push(Value::Num(1.0));
        fib.stack.push(Value::Num(2.0));
        fib.stack.push(Value::Num(3.0));
        vm.push_frame_stack(host, fib, f3, Value::Null, Value::Null, 3, RetMode::Discard);
        let rel = time("  part: release_frame_places walk (3 args, 6 registers)", |_| {
            let top = fib.frames.len() - 1;
            let (f, rest) = (fib.frames.last_mut().expect("pushed"), &fib.slots);
            vm.release_frame_places(host, f, rest, top);
        });
        let _ = vm.do_return(host, fib, Some(Value::Num(1.0)));
        time("  part: statement_boundary", |_| {
            vm.statement_boundary(host, fib);
        });
        eprintln!("call_cost: {:<58} {:6.1} ns", "  so the push (with3 - its return)", push3 - drop3);
        eprintln!("call_cost: {:<58} {:6.1} ns", "  so the return beyond pop+drop and the release walk", with3 - push3 - rel);
        time("pc write (frame.pc = site)", |i| {
            Vm::frame(fib).pc = black_box(i as usize);
        });
        let plain = time("native call, plain return", |i| {
            black_box(callee_plain(black_box(i as f32)));
        });
        let checked = time("native call through a Result with `?`", |i| {
            black_box(caller(black_box(i as f32)).is_ok());
        });
        eprintln!("call_cost: {:<58} {:6.1} ns", "  so the error check", checked - plain);
        time("native call end to end: frame, 3 arguments, boxed-trap check", |i| {
            black_box(native_f3(vm, host, fib, f3, Value::Num(i as f32 + 1.0), Value::Num(2.0), Value::Num(3.0)).is_ok());
        });
        let mut frames: Vec<Light> = Vec::with_capacity(256);
        let mut slots: Vec<Value> = Vec::with_capacity(4096);
        time("light frame push + pop, 3 number arguments", |i| {
            let base = slots.len() as u32;
            slots.push(Value::Num(i as f32));
            slots.push(Value::Num(2.0));
            slots.push(Value::Num(3.0));
            frames.push(Light { proc: f3, pc: 0, slots: base, src: Value::Null, usr: Value::Null });
            black_box(&frames);
            let f = frames.pop().expect("pushed");
            black_box((f.proc, f.pc, &f.src, &f.usr));
            slots.truncate(f.slots as usize);
        });
    }
}
