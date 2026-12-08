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
pub struct Entry<H> {
    /// The proc path it was generated from (the selector, the stale report).
    pub label: &'static str,
    /// [`shape_hash`] of the body it was generated from.
    pub shape: u64,
    pub body: NativeBody<H>,
}

impl<H> Clone for Entry<H> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<H> Copy for Entry<H> {}

/// The installed bodies by proc and what the install did ([`Vm::install_aot`]).
#[derive(Default)]
pub(crate) struct AotState {
    /// `Vec<Option<NativeBody<H>>>` by proc index, for the host type the bodies were made for.
    table: Option<Box<dyn Any>>,
    /// Frames the run loop ran through a generated body (counted per entry into a body).
    pub entered: u64,
    /// Number-run checks that failed (`deopt`) and instructions a body ran through `fallback` (a pc with no arm, or after a
    /// deopt), by proc index: what a body hands back to the interpreter (the boot report prints the top rows).
    pub deopts: std::collections::HashMap<u32, u64>,
    pub fallbacks: std::collections::HashMap<u32, u64>,
    /// Bodies are installed: the run loop counts its frame switches by kind ([`AotState::note_transition`]).
    pub counting: bool,
    /// Frame switches of the run loop, `[cause][from generated][to generated]`; cause 0 a run starts (no segment before it in
    /// this loop), 1 a call (the frame count grew), 2 a return (it shrank), 3 the same frame again (an `exec` left to the loop,
    /// a budget charge, a trap settled).
    pub transitions: [[[u64; 2]; 2]; 4],
}

impl AotState {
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
}

impl AotReport {
    pub fn summary(&self) -> String {
        format!(
            "aot: {} generated bodies, {} procs installed, {} stale, {} not selected",
            self.offered,
            self.installed,
            self.stale.len(),
            self.not_selected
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
        let mut by_shape: std::collections::HashMap<u64, NativeBody<H>> = std::collections::HashMap::with_capacity(entries.len());
        for e in entries {
            by_shape.entry(e.shape).or_insert(e.body);
        }
        let mut report = AotReport { offered: by_shape.len(), ..AotReport::default() };
        let mut table: Vec<Option<NativeBody<H>>> = vec![None; image.procs.len()];
        // Paths that still have a proc of a generated shape (the rest of the labels are stale).
        let mut fresh: std::collections::HashSet<&[u8]> = std::collections::HashSet::new();
        for (i, d) in image.procs.iter().enumerate() {
            let shape = shape_hash(&image, ProcId(i as u32));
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
        out
    }

    /// Failed number-run checks and fallback instructions so far, by proc, heaviest first: `(proc, deopts, fallbacks)`.
    pub fn aot_handbacks(&self) -> Vec<(ProcId, u64, u64)> {
        let mut procs: Vec<u32> = self.aot.deopts.keys().chain(self.aot.fallbacks.keys()).copied().collect();
        procs.sort_unstable();
        procs.dedup();
        let mut out: Vec<(ProcId, u64, u64)> = procs
            .into_iter()
            .map(|p| (ProcId(p), self.aot.deopts.get(&p).copied().unwrap_or(0), self.aot.fallbacks.get(&p).copied().unwrap_or(0)))
            .collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.1 + r.2));
        out
    }

    /// The decoded form of `proc` (what the generator emits from; the same decoder the interpreter runs).
    pub fn aot_decoded(&mut self, proc: ProcId) -> Arc<[Fast]> {
        self.fast_code(proc)
    }
}

// ---- What generated bodies call (besides the `Vm::op_*` methods). ----

/// The running frame's pc.
#[inline(always)]
pub fn pc(fib: &mut Fiber) -> usize {
    Vm::frame(fib).pc
}

/// Set the running frame's pc (to the next instruction, before running one, as the interpreter loop does).
#[inline(always)]
pub fn set_pc(fib: &mut Fiber, pc: usize) {
    Vm::frame(fib).pc = pc;
}

/// The frame count when a body starts: an `exec` that leaves it unchanged stayed in the frame.
#[inline(always)]
pub fn depth(fib: &Fiber) -> usize {
    fib.frames.len()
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

/// An instruction returned `Ok(Step::Next)` through `exec` (or a call that pushed nothing): the interpreter would go round its
/// frame loop. `true` when the frame is still the body's and the budget allows: the body carries on itself, charged as the
/// loop would charge it.
#[inline(always)]
pub fn stay(vm: &mut Vm, fib: &Fiber, left: &mut u64, depth: usize) -> bool {
    fib.frames.len() == depth && back_edge(vm, fib, left)
}

/// How a body goes on after an op that may jump or leave.
pub enum Next {
    /// The next instruction.
    Fall,
    /// Wherever the frame's pc now points.
    Goto,
    /// Back to the run loop with this.
    Leave(Flow),
}

/// The flow of an op that may jump (`jump`), fall back to `exec` or call: as the interpreter loop treats it.
#[inline(always)]
pub fn after(vm: &mut Vm, fib: &Fiber, left: &mut u64, depth: usize, flow: Flow, jump: bool) -> Next {
    match flow {
        Flow::Same if jump => Next::Goto,
        Flow::Same => Next::Fall,
        Flow::Back => {
            if back_edge(vm, fib, left) {
                Next::Goto
            } else {
                Next::Leave(Flow::Out(Ok(Step::Next)))
            }
        }
        Flow::Out(Ok(Step::Next)) if stay(vm, fib, left, depth) => Next::Goto,
        other => Next::Leave(other),
    }
}

/// One instruction as the interpreter runs it (a resume point the body has no arm for, or a decoded form other than the one the
/// body was generated for).
#[inline(never)]
pub fn step_one<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, insn: &Insn, fast: Fast) -> Flow {
    vm.step(host, fib, insn, fast)
}

/// One instruction the body has no inline code for, with the loop's work around it: the reclaim check, `at` and the pc, the
/// interpreter's own step, then the flow as `kind` reads it (0: an op that stays in the frame or leaves it, never jumps; 1: may
/// call; 2: may jump). Out of line, so each such instruction costs the body one call's worth of code.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub fn exec_at<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, code: &[Insn], fast: &[Fast], pc: usize, at: &mut usize, left: &mut u64, depth: usize, kind: u8) -> Next {
    if due(vm, host, fib) {
        return Next::Leave(Flow::Out(Ok(Step::Next)));
    }
    *at = pc;
    set_pc(fib, pc + 1);
    let fl = vm.step(host, fib, &code[pc], fast[pc]);
    match kind {
        0 => match fl {
            Flow::Out(_) => Next::Leave(fl),
            _ => Next::Fall,
        },
        1 => after(vm, fib, left, depth, fl, false),
        _ => after(vm, fib, left, depth, fl, true),
    }
}

/// The body's fallback arm: interpret the instruction at `pc` exactly as the loop would (the end of the code returns).
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub fn fallback<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, code: &[Insn], fast: &[Fast], pc: usize, at: &mut usize, left: &mut u64, depth: usize) -> Next {
    *at = pc;
    let proc = Vm::frame(fib).proc.0;
    *vm.aot.fallbacks.entry(proc).or_insert(0) += 1;
    let (Some(insn), Some(f)) = (code.get(pc), fast.get(pc)) else {
        return Next::Leave(vm.op_end(host, fib));
    };
    if due(vm, host, fib) {
        return Next::Leave(Flow::Out(Ok(Step::Next)));
    }
    set_pc(fib, pc + 1);
    let flow = vm.step(host, fib, insn, *f);
    match after(vm, fib, left, depth, flow, true) {
        Next::Fall => Next::Goto,
        n => n,
    }
}

// ---- The shape a body was generated from. ----

struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn byte(&mut self, b: u8) {
        self.0 ^= u64::from(b);
        self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
    }
    fn u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.byte(b);
        }
    }
    fn tag(&mut self, t: u8) {
        self.byte(t);
    }
}

impl std::hash::Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.byte(b);
        }
    }
}

/// The shape of `proc`'s body: what a generated body depends on. Opcodes, the instruction count, and per operand its kind with
/// every payload a body bakes in (targets, words, local and argument indices, number constants); payloads that are image ids
/// (strings, procs, types, globals, resources) are masked, a body reads them from the decoded form. Two procs of one shape run
/// the same generated body correctly.
pub fn shape_hash(image: &ProgramImage, proc: ProcId) -> u64 {
    let code = &image.procs[proc.index()].code;
    let mut h = Fnv::new();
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

fn shape_value(h: &mut Fnv, v: &ImgValue) {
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

fn shape_operand(h: &mut Fnv, o: &Operand) {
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

fn shape_var(h: &mut Fnv, v: &VarRef) {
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

// ---- Inline fast paths for the cheap, frequent ops. Each does the number case of its `Vm::op_*` method in place (with the
// shared number helpers `Vm::cmp_num` / `Vm::arith_num`) and calls the method itself, not inlined, for anything else, so a
// body's instruction is a few machine instructions without copying the method's whole code into every site (which made the
// compile cost about 12 ms per generated instruction). ----

#[inline(never)]
fn slow_get_local<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
    vm.op_get_local(host, fib, i)
}

#[inline(never)]
fn slow_get_arg<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
    vm.op_get_arg(host, fib, i)
}

#[inline(never)]
fn slow_set_local<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
    vm.op_set_local(host, fib, i)
}

#[inline(never)]
fn slow_cmp<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, op: u16) -> Flow {
    vm.op_cmp(host, fib, op)
}

#[inline(never)]
fn slow_arith<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, op: u16) -> Flow {
    vm.op_arith(host, fib, op)
}

#[inline(never)]
fn slow_test(fib: &mut Fiber) -> Flow {
    Vm::op_test(fib)
}

/// GetVar of a local: a number is pushed as is (`live` and the clone matter only for references).
#[inline(always)]
pub fn get_local<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
    if let Some(Value::Num(n)) = Vm::frame(fib).locals.get(i as usize) {
        let n = *n;
        fib.stack.push(Value::Num(n));
        return Flow::Same;
    }
    slow_get_local(vm, host, fib, i)
}

#[inline(always)]
pub fn get_arg<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
    if let Some(Value::Num(n)) = Vm::frame(fib).args.get(i as usize) {
        let n = *n;
        fib.stack.push(Value::Num(n));
        return Flow::Same;
    }
    slow_get_arg(vm, host, fib, i)
}

/// SetVar of a local: a number over a number or null is a plain store (`store_var` lets nothing go for those).
#[inline(always)]
pub fn set_local<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
    let base = Vm::frame(fib).base;
    if fib.stack.len() > base {
        if let Some(Value::Num(n)) = fib.stack.last() {
            let n = *n;
            let f = Vm::frame(fib);
            if let Some(slot @ (Value::Num(_) | Value::Null)) = f.locals.get_mut(i as usize) {
                *slot = Value::Num(n);
                fib.stack.pop();
                return Flow::Same;
            }
        }
    }
    slow_set_local(vm, host, fib, i)
}

#[inline(always)]
pub fn push_num(fib: &mut Fiber, n: f32) -> Flow {
    fib.stack.push(Value::Num(n));
    Flow::Same
}

/// Tlt..Tge of two numbers on top: the boolean replaces them.
#[inline(always)]
pub fn cmp<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, op: u16) -> Flow {
    let len = fib.stack.len();
    if len >= Vm::frame(fib).base + 2 {
        if let [Value::Num(x), Value::Num(y)] = &fib.stack[len - 2..] {
            let r = Vm::cmp_num(op, *x, *y);
            fib.stack.truncate(len - 1);
            fib.stack[len - 2] = Value::bool(r);
            return Flow::Same;
        }
    }
    slow_cmp(vm, host, fib, op)
}

/// Add..Bxor of two numbers on top: the result replaces them.
#[inline(always)]
pub fn arith<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, op: u16) -> Flow {
    let len = fib.stack.len();
    if len >= Vm::frame(fib).base + 2 {
        if let [Value::Num(x), Value::Num(y)] = &fib.stack[len - 2..] {
            if let Some(r) = Vm::arith_num(op, *x, *y) {
                fib.stack.truncate(len - 1);
                fib.stack[len - 2] = Value::Num(r);
                return Flow::Same;
            }
        }
    }
    slow_arith(vm, host, fib, op)
}

/// Test of a number on top.
#[inline(always)]
pub fn test(fib: &mut Fiber) -> Flow {
    let len = fib.stack.len();
    if len > Vm::frame(fib).base {
        if let Some(v @ Value::Num(_)) = fib.stack.last() {
            let t = v.truthy();
            fib.stack.truncate(len - 1);
            Vm::frame(fib).flag = t;
            return Flow::Same;
        }
    }
    slow_test(fib)
}

// ---- Number runs (aot-gen `Virt`): the values stay in Rust `f32` locals; each speculation is checked where it is made. ----

/// A number run's value onto the fiber's stack (the run ends, or a check failed).
#[inline(always)]
pub fn push_f32(fib: &mut Fiber, n: f32) {
    fib.stack.push(Value::Num(n));
}

/// Local `i` when it holds a number (what `op_get_local` would push).
#[inline(always)]
pub fn num_local(fib: &mut Fiber, i: u32) -> Option<f32> {
    match Vm::frame(fib).locals.get(i as usize) {
        Some(Value::Num(n)) => Some(*n),
        _ => None,
    }
}

/// Argument `i` when it holds a number (what `op_get_arg` would push).
#[inline(always)]
pub fn num_arg(fib: &mut Fiber, i: u32) -> Option<f32> {
    match Vm::frame(fib).args.get(i as usize) {
        Some(Value::Num(n)) => Some(*n),
        _ => None,
    }
}

/// SetVar of a number into local `i` when the slot holds a number or null (nothing to let go: `op_set_local` does the same
/// store); `false` leaves it to the interpreter.
#[inline(always)]
pub fn store_num_local(fib: &mut Fiber, i: u32, n: f32) -> bool {
    match Vm::frame(fib).locals.get_mut(i as usize) {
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
/// body goes on at the frame's pc.
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub fn deopt<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, code: &[Insn], fast: &[Fast], pc: usize, at: &mut usize, left: &mut u64, depth: usize) -> Result<usize, Flow> {
    set_pc(fib, pc);
    let proc = Vm::frame(fib).proc.0;
    *vm.aot.deopts.entry(proc).or_insert(0) += 1;
    match fallback(vm, host, fib, code, fast, pc, at, left, depth) {
        Next::Leave(x) => Err(x),
        _ => Ok(Vm::frame(fib).pc),
    }
}
