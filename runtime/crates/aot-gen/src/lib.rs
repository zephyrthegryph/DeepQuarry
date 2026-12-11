//! The AOT generator (`runtime/docs/aot.md`): reads program images and writes one Rust function per proc shape into
//! `game-aot/src/gen/`, a state machine over the proc's resume points that calls the interpreter's own per-instruction methods
//! (`Vm::op_*`, `fastcode.rs`) in the order the code runs them.
//!
//! Per proc: the decoded form comes from the interpreter's decoder (`Vm::aot_decoded`), so every shape and fallback is the
//! interpreter's. Resume points are the entry, every branch destination, and the instruction after anything that may leave
//! the body (a call, an `exec`, a jump); each is an arm of the body's `match pc`. Inside an arm the instructions run in order.
//! An instruction with no emitter runs through `exec` (`op_generic`), so every proc is eligible; a pc the body has no arm for
//! (an unwinding `try` landing mid-arm, say) is interpreted by the fallback arm.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

use rustydream_bvm::Vm;
use rustydream_bvm::aot::{self, Fast, shape_hash};
use rustydream_image::{Insn, Operand, ProcId, ProgramImage};

pub mod sleep;

/// How a generated instruction goes on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// Stays in the frame and falls through (or traps).
    Straight,
    /// May move the pc (a jump): the body dispatches on the frame's pc after it.
    Jump,
    /// May leave the frame or fall back to `exec`: the instruction after it is a resume point.
    Leave,
    /// Ends the frame.
    Return,
}

fn kind_of(f: &Fast) -> Kind {
    match f {
        // May push a frame (a call, `New()`, an operator proc) or leave by `exec`: the next instruction is a resume point.
        Fast::Generic
        | Fast::NewNoArgs
        | Fast::CallMethod { .. }
        | Fast::CallGlob { .. }
        | Fast::IncLocal { .. }
        | Fast::AugLocal { .. }
        | Fast::ListGet
        | Fast::ListSet => Kind::Leave,
        Fast::Jmp(_) | Fast::JmpBack(_) | Fast::Jnz(_) | Fast::Jz(_) | Fast::JmpOr(_) | Fast::JmpAnd(_) | Fast::ForRangeLocal { .. } | Fast::SetCacheJz { .. } => {
            Kind::Jump
        }
        // Goes on three instructions later (or falls through when it runs only the first): the body dispatches on the pc.
        Fast::SrcVarsGet { .. } => Kind::Jump,
        Fast::Ret | Fast::End => Kind::Return,
        // Listed, not a wildcard: a new decoded form must be given its kind here (runtime/docs/aot.md, "Adding an emitter").
        Fast::Nop
        | Fast::Line
        | Fast::SetArg(..)
        | Fast::GetDot
        | Fast::SetDot
        | Fast::GetSrc
        | Fast::GetGlobal(..)
        | Fast::SetGlobal(..)
        | Fast::GetLocal(..)
        | Fast::GetArg(..)
        | Fast::SetLocal(..)
        | Fast::GetLocalField { .. }
        | Fast::GetArgField { .. }
        | Fast::GetSrcField { .. }
        | Fast::GetCacheField { .. }
        | Fast::SetLocalField { .. }
        | Fast::SetSrcField { .. }
        | Fast::SetCacheField { .. }
        | Fast::PushNum(..)
        | Fast::Test
        | Fast::PushNull
        | Fast::PushStr(..)
        | Fast::Not
        | Fast::IsNull
        | Fast::GetFlag
        | Fast::PushCache
        | Fast::PopCache
        | Fast::IsText
        | Fast::PushConst
        | Fast::Pop
        | Fast::PopN(..)
        | Fast::Teq
        | Fast::Tne
        | Fast::Cmp(..)
        | Fast::Arith(..)
        | Fast::IsType
        | Fast::Check2 => Kind::Straight,
    }
}

fn targets(insn: &Insn, out: &mut Vec<u32>) {
    for o in &insn.operands {
        match o {
            Operand::Target(t) => out.push(*t),
            Operand::Switch { cases, default } => {
                out.extend(cases.iter().map(|c| c.1));
                out.push(*default);
            }
            Operand::PickSwitch { cases, default } => {
                out.extend(cases.iter().map(|c| c.1));
                out.push(*default);
            }
            Operand::RangeSwitch { ranges, exact, default } => {
                out.extend(ranges.iter().map(|c| c.2));
                out.extend(exact.iter().map(|c| c.1));
                out.push(*default);
            }
            Operand::PickProb(ts) => out.extend(ts.iter().copied()),
            _ => {}
        }
    }
}

/// The resume points of a body: its arms.
fn resume_points(code: &[Insn], fast: &[Fast]) -> BTreeSet<usize> {
    let mut starts = BTreeSet::new();
    starts.insert(0);
    let mut ts = Vec::new();
    for (pc, insn) in code.iter().enumerate() {
        ts.clear();
        targets(insn, &mut ts);
        for t in &ts {
            if (*t as usize) < code.len() {
                starts.insert(*t as usize);
            }
        }
        if kind_of(&fast[pc]) != Kind::Straight && pc + 1 < code.len() {
            starts.insert(pc + 1);
        }
    }
    starts
}

/// How a block function goes on after a helper that may move the pc returned `p` (`aot::FALL`: the next instruction): the
/// function's own first instruction (`g0`: a loop whose head starts this function) is re-entered without going back to the
/// dispatcher; any other pc (and `aot::LEAVE`) is the dispatcher's.
fn moves(out: &mut String, call: &str, g0: usize) {
    let _ = writeln!(out, "                let p = {call}; if p != aot::FALL {{ if p == {g0} {{ entry = {g0}; continue 'top; }} return p; }}");
}

/// Go to `t` (a constant): the arm's own first instruction is a `continue`, anything else goes back to the dispatcher.
fn goto(out: &mut String, pc: usize, t: usize, g0: usize) {
    if t == g0 {
        let _ = writeln!(out, "                entry = {g0}; continue 'top;");
    } else if t > pc {
        forward(out, t);
    } else {
        let _ = writeln!(out, "                return {t};");
    }
}

thread_local! {
    /// The body being emitted: its direct field sites, pc to slot (aot-5, [`direct_sites`]).
    static DIRECT: std::cell::RefCell<BTreeMap<usize, u32>> = Default::default();
}

thread_local! {
    /// The body being emitted: the arguments and locals the type table proves hold only numbers, for every proc of its shape
    /// (aot-7; read as numbers, each read still checked).
    static PROVEN: std::cell::RefCell<(BTreeSet<u32>, BTreeSet<u32>)> = Default::default();
}

thread_local! {
    /// The body being emitted: the direct field reads and global reads (pcs) the type table proves give only numbers or null,
    /// for every proc of its shape (aot-8; read as numbers, each read still checked).
    static NUMBER_SITES: std::cell::RefCell<BTreeSet<usize>> = Default::default();
}

thread_local! {
    /// The body being emitted: the instructions it runs through the helper table (pc and decoded tag), for `--ops-out`.
    static OUT_OF_LINE: std::cell::RefCell<Vec<(usize, u8)>> = Default::default();
}

thread_local! {
    /// The body being emitted: its name and, per entry point, the block function that holds it (`emit_body`).
    static GROUPS: std::cell::RefCell<(String, BTreeMap<usize, usize>)> = Default::default();
}

/// A forward jump (or the fall-through into the next block function) calls the target's block function in tail position
/// (aot-4) instead of returning its pc to the dispatcher, which matched the pc again: 1,249 of the top-300 boot's 3,182 samples
/// in bodies were in the dispatchers. Every jump target starts a block function and groups are runs of the sorted entries, so a
/// forward call always enters a later block function: a chain nests at most once per block function, and a backward jump
/// returns to the dispatcher, so a loop never nests. LLVM emits the call as a jump (443 of 444 in a sample of the top 300).
fn forward(out: &mut String, t: usize) {
    let g = GROUPS.with(|g| {
        let g = g.borrow();
        g.1.get(&t).map(|g0| format!("{}_{g0}", g.0))
    });
    match g {
        Some(f) => {
            let _ = writeln!(out, "                return {f}(cx, {t});");
        }
        None => {
            let _ = writeln!(out, "                return {t};");
        }
    }
}

/// A helper that stays in the frame or leaves.
fn straight(out: &mut String, call: &str) {
    let _ = writeln!(out, "                if {call} != aot::FALL {{ return aot::LEAVE; }}");
}

/// Ops with a helper of their own in `aot.rs` (cheap and frequent: the number case done in place); the rest run through
/// `aot::xk` (the interpreter's own step on the instruction, one small function per decoded variant).
fn inline(f: &Fast) -> bool {
    matches!(
        f,
        Fast::Nop
            | Fast::Line
            | Fast::GetLocal(_)
            | Fast::GetArg(_)
            | Fast::SetLocal(_)
            | Fast::PushNum(_)
            | Fast::PushNull
            | Fast::Test
            | Fast::Not
            | Fast::Jmp(_)
            | Fast::JmpBack(_)
            | Fast::Jz(_)
            | Fast::Jnz(_)
            | Fast::Cmp(_)
            | Fast::Arith(_)
            | Fast::GetSrc
            | Fast::GetGlobal(_)
            | Fast::PushStr(_)
            | Fast::IsNull
            | Fast::Pop
            | Fast::JmpOr(_)
            | Fast::JmpAnd(_)
    )
}

/// The operand stack in Rust locals (aot-7, runtime/docs/aot.md "Values in Rust locals"; numbers since step 3, "Numbers"). Inside
/// an arm the values the interpreter would push are Rust locals: `f32` expressions for numbers (a `PushNum`, a `GetLocal` of a
/// local the code only ever gives numbers, `Arith`/`Cmp` of two numbers), `Value` locals for anything else (a read of a local, an
/// argument, `src`, a global or a text constant). The ops that consume them (`SetLocal`, `Test`, `Not`, `IsNull`, `Pop`, the
/// number ops) take them from there. Every speculation is checked where it is made (the local holds a number, the division is
/// not by zero, the slot a store overwrites is a number or null); a failed check pushes the values, sets the pc to the
/// instruction and interprets it (`aot::deopt`), so a wrong guess costs speed, never behaviour. The values are pushed (`flush`)
/// before the first instruction that is not part of the run, and before a reclaim pass can look at the stack.
enum Ent {
    /// A number: an `f32` expression.
    N(String),
    /// A value: a `Value` local, moved once.
    V(String),
}

/// The most values a run holds in Rust locals before it pushes them (`emit_insn`).
const MAX_IN_HAND: usize = 16;

struct Virt<'a> {
    /// The values the interpreter would have on top of its stack, bottom first.
    stack: Vec<Ent>,
    /// Instructions emitted into the run since its start (a `Nop` inside one has no code).
    dirty: bool,
    next: usize,
    num_locals: &'a BTreeSet<u32>,
    num_args: &'a BTreeSet<u32>,
    /// The truth the run's last op (a `Test`) wrote to the flag register, for the jump right after it.
    flag: Option<String>,
}

impl Virt<'_> {
    fn fresh(&mut self) -> String {
        self.next += 1;
        format!("v{}", self.next)
    }

    /// The pushes that put the run's values on the fiber's stack.
    fn pushes(stack: &[Ent]) -> String {
        stack
            .iter()
            .map(|e| match e {
                Ent::N(x) => format!("aot::push_f32(cx.fib, {x}); "),
                Ent::V(x) => format!("aot::push_v(cx.fib, {x}); "),
            })
            .collect()
    }

    /// A failed check at `pc`: the values on the stack, the instruction interpreted.
    fn deopt(stack: &[Ent], pc: usize) -> String {
        format!("{{ {}return aot::deopt(cx, {pc}); }}", Virt::pushes(stack))
    }

    /// After an op at `pc` that may have marked a reclaim pass due: the interpreter's check before the next instruction. With
    /// values in hand they are pushed first and the body goes on from the dispatcher at the next instruction.
    fn settle(&self, out: &mut String, pc: usize) {
        if self.stack.is_empty() {
            let _ = writeln!(out, "                if aot::settle(cx) != aot::FALL {{ return aot::LEAVE; }}");
        } else {
            let _ = writeln!(out, "                if aot::pass_due(cx) {{ {}aot::set_pc(cx.fib, {n}); if aot::settle(cx) != aot::FALL {{ return aot::LEAVE; }} return {n}; }}", Virt::pushes(&self.stack), n = pc + 1);
        }
    }

    /// The top as a number: a number as it is, a value checked (a failed check deopts at `pc`).
    fn top_num(&mut self, out: &mut String, pc: usize, depth: usize) -> Option<String> {
        let i = self.stack.len().checked_sub(depth + 1)?;
        if let Ent::N(x) = &self.stack[i] {
            return Some(x.clone());
        }
        None.or_else(|| {
            let Ent::V(v) = &self.stack[i] else { unreachable!() };
            let v = v.clone();
            let x = self.fresh();
            let _ = writeln!(out, "                let {x} = match aot::as_num(&{v}) {{ Some(n) => n, None => {} }};", Virt::deopt(&self.stack, pc));
            self.stack[i] = Ent::N(x.clone());
            Some(x)
        })
    }

    /// Before an instruction that is not part of the run (at `pc`), or the arm's end.
    fn flush(&mut self, out: &mut String, _pc: usize) {
        if !self.stack.is_empty() {
            let _ = writeln!(out, "                {}", Virt::pushes(&self.stack));
            self.stack.clear();
        }
        self.dirty = false;
    }
}

/// Locals the code gives only numbers: the targets of `++`/`+=`/`for (i in a to b)`, and of a `SetLocal` right after a number
/// constant, an arithmetic or comparison result or a read of another such local (to a fixed point); minus any local the code
/// reads a field of, and any local with a store that does not look like a number store. A guess, not a proof: it picks the
/// reads `Virt` speculates on (each is checked).
fn number_locals(code: &[Insn], fast: &[Fast]) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    let mut not = BTreeSet::new();
    for f in fast {
        match *f {
            Fast::IncLocal { local, .. } | Fast::AugLocal { local, .. } | Fast::ForRangeLocal { local, .. } => {
                out.insert(local);
            }
            Fast::GetLocalField { local, .. } | Fast::SetLocalField { local, .. } => {
                not.insert(local);
            }
            _ => {}
        }
    }
    let mut targets_at = BTreeSet::new();
    let mut ts = Vec::new();
    for insn in code {
        ts.clear();
        targets(insn, &mut ts);
        targets_at.extend(ts.iter().map(|t| *t as usize));
    }
    loop {
        let before = out.len();
        for pc in 1..fast.len() {
            let Fast::SetLocal(i) = fast[pc] else { continue };
            if targets_at.contains(&pc) {
                continue;
            }
            let num = match fast[pc - 1] {
                Fast::PushNum(_) | Fast::Arith(_) | Fast::Cmp(_) => true,
                Fast::GetLocal(j) => out.contains(&j),
                _ => false,
            };
            if num {
                out.insert(i);
            }
        }
        if out.len() == before {
            break;
        }
    }
    out.retain(|i| !not.contains(i));
    // Every store must look like a number store (aot-3): a local that also takes a value of another kind (a store at a jump
    // target, whose value came by more than one path, or after anything but a number result) failed its check on every
    // read in the boot (`look_cache_key`: 320,000 failed checks, each followed by the rest of its block interpreted).
    loop {
        let before = out.len();
        for pc in 0..fast.len() {
            let Fast::SetLocal(i) = fast[pc] else { continue };
            if !out.contains(&i) {
                continue;
            }
            // A null store a number store overwrites at once (`var/i` then `i = 1`: a `for` loop's counter) is dead.
            let dead_null = pc > 0
                && matches!(fast[pc - 1], Fast::PushNull)
                && matches!(fast.get(pc + 1), Some(Fast::PushNum(_)))
                && matches!(fast.get(pc + 2), Some(Fast::SetLocal(j)) if *j == i)
                && !targets_at.contains(&(pc + 1))
                && !targets_at.contains(&(pc + 2));
            let num = pc > 0
                && !targets_at.contains(&pc)
                && (dead_null
                    || match fast[pc - 1] {
                        Fast::PushNum(_) | Fast::Arith(_) | Fast::Cmp(_) => true,
                        Fast::GetLocal(j) => out.contains(&j),
                        _ => false,
                    });
            if !num {
                out.remove(&i);
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}

/// Arguments the code never assigns and uses as an operand of arithmetic or a comparison (`GetArg`, then one number push, then
/// the operator; or a number push, `GetArg`, the operator). A guess, as for locals.
fn number_args(fast: &[Fast], num_locals: &BTreeSet<u32>) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    let pushes_num = |f: &Fast| matches!(f, Fast::PushNum(_) | Fast::GetArg(_)) || matches!(f, Fast::GetLocal(j) if num_locals.contains(j));
    for w in fast.windows(3) {
        if !matches!(w[2], Fast::Arith(_) | Fast::Cmp(_)) {
            continue;
        }
        if let Fast::GetArg(i) = w[0] {
            if pushes_num(&w[1]) {
                out.insert(i);
            }
        }
        if let Fast::GetArg(i) = w[1] {
            if pushes_num(&w[0]) {
                out.insert(i);
            }
        }
    }
    for f in fast {
        if let Fast::SetArg(i) = *f {
            out.remove(&i);
        }
    }
    out
}

/// Emit `f` as part of the run when it can be (true), else nothing (false: the caller flushes and emits it).
fn emit_virtual(out: &mut String, v: &mut Virt, pc: usize, f: &Fast) -> bool {
    let n = v.stack.len();
    let num_at = |v: &Virt, d: usize| n > d && matches!(v.stack[n - 1 - d], Ent::N(_));
    match *f {
        Fast::Nop if v.dirty || !v.stack.is_empty() => {}
        Fast::PushNum(x) => v.stack.push(Ent::N(format!("f32::from_bits({:#x})", x.to_bits()))),
        Fast::PushNull => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = Value::Null;");
            v.stack.push(Ent::V(x));
        }
        // Image ids (a string, a global) are read from the decoded form: a body serves every proc of its shape, in any image.
        Fast::PushStr(_) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = match aot::text(cx, {pc}) {{ Some(v) => v, None => {} }};", Virt::deopt(&v.stack, pc));
            v.stack.push(Ent::V(x));
        }
        Fast::GetLocal(i) if v.num_locals.contains(&i) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = match aot::num_local(cx.fib, {i}) {{ Some(n) => n, None => {} }};", Virt::deopt(&v.stack, pc));
            v.stack.push(Ent::N(x));
        }
        Fast::GetArg(i) if v.num_args.contains(&i) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = match aot::num_arg(cx.fib, {i}) {{ Some(n) => n, None => {} }};", Virt::deopt(&v.stack, pc));
            v.stack.push(Ent::N(x));
        }
        Fast::GetLocal(i) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = aot::read_local(cx, {i});");
            v.stack.push(Ent::V(x));
        }
        Fast::GetArg(i) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = aot::read_arg(cx, {i});");
            v.stack.push(Ent::V(x));
        }
        Fast::GetSrc => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = aot::read_src(cx);");
            v.stack.push(Ent::V(x));
        }
        // A global the table proves holds only numbers or null (aot-8): read as a number (a null fails the check).
        Fast::GetGlobal(_) if NUMBER_SITES.with(|d| d.borrow().contains(&pc)) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = match aot::global_num(cx, {pc}) {{ Some(n) => n, None => {} }};", Virt::deopt(&v.stack, pc));
            v.stack.push(Ent::N(x));
        }
        Fast::GetGlobal(_) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = match aot::read_global(cx, {pc}) {{ Some(v) => v, None => {} }};", Virt::deopt(&v.stack, pc));
            v.stack.push(Ent::V(x));
        }
        // Two numbers, or a number and a value checked to be one (two values go to the op's helper: `+` of texts).
        Fast::Arith(op) if n >= 2 && (num_at(v, 0) || num_at(v, 1)) => {
            let b = v.top_num(out, pc, 0).unwrap();
            let a = v.top_num(out, pc, 1).unwrap();
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = match Vm::arith_num({op:#x}, {a}, {b}) {{ Some(r) => r, None => {} }};", Virt::deopt(&v.stack, pc));
            v.stack.truncate(n - 2);
            v.stack.push(Ent::N(x));
        }
        Fast::Cmp(op) if n >= 2 && (num_at(v, 0) || num_at(v, 1)) => {
            let b = v.top_num(out, pc, 0).unwrap();
            let a = v.top_num(out, pc, 1).unwrap();
            let x = v.fresh();
            let _ = writeln!(out, "                let {x}: f32 = if Vm::cmp_num({op:#x}, {a}, {b}) {{ 1.0 }} else {{ 0.0 }};");
            v.stack.truncate(n - 2);
            v.stack.push(Ent::N(x));
        }
        Fast::SetLocal(i) if n >= 1 => match v.stack.pop().unwrap() {
            Ent::N(x) => {
                v.stack.push(Ent::N(x.clone()));
                let _ = writeln!(out, "                if !aot::store_num_local(cx.fib, {i}, {x}) {}", Virt::deopt(&v.stack, pc));
                v.stack.pop();
            }
            Ent::V(x) => {
                let _ = writeln!(out, "                aot::store_local(cx, {i}, {x});");
                v.settle(out, pc);
            }
        },
        // `op_inc_local`'s number case (`++`/`--`, pushing the new value, the old one or nothing).
        Fast::IncLocal { local, op } if v.num_locals.contains(&local) && (0x62..=0x67).contains(&op) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = match aot::num_local(cx.fib, {local}) {{ Some(n) => n, None => {} }};", Virt::deopt(&v.stack, pc));
            let y = v.fresh();
            let d = if matches!(op, 0x62 | 0x63 | 0x66) { "+" } else { "-" };
            let _ = writeln!(out, "                let {y} = {x} {d} 1.0;");
            let _ = writeln!(out, "                aot::put_num_local(cx.fib, {local}, {y});");
            match op {
                0x62 | 0x64 => v.stack.push(Ent::N(y)),
                0x63 | 0x65 => v.stack.push(Ent::N(x)),
                _ => {}
            }
        }
        // `op_aug_local`'s number case (`+=`/`-=` of a number on top into a number local).
        Fast::AugLocal { local, op } if num_at(v, 0) && v.num_locals.contains(&local) => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = match aot::num_local(cx.fib, {local}) {{ Some(n) => n, None => {} }};", Virt::deopt(&v.stack, pc));
            let Some(Ent::N(r)) = v.stack.pop() else { unreachable!() };
            let y = v.fresh();
            let d = if op == 0x45 { "+" } else { "-" };
            let _ = writeln!(out, "                let {y} = {x} {d} {r};");
            let _ = writeln!(out, "                aot::aug_num_local(cx.fib, {local}, {y});");
        }
        Fast::Test if n >= 1 => {
            let t = v.fresh();
            match v.stack.pop().unwrap() {
                Ent::N(x) => {
                    let _ = writeln!(out, "                let {t} = aot::test_n(cx.fib, {x});");
                }
                Ent::V(x) => {
                    let _ = writeln!(out, "                let {t} = aot::test_v(cx.fib, {x});");
                }
            }
            let _ = writeln!(out, "                // {pc}: {f:?} (in hand)");
            v.dirty = true;
            v.flag = Some(t);
            return true;
        }
        Fast::Not if n >= 1 => {
            let y = v.fresh();
            match v.stack.pop().unwrap() {
                Ent::N(x) => {
                    let _ = writeln!(out, "                let {y}: f32 = if {x} != 0.0 {{ 0.0 }} else {{ 1.0 }};");
                }
                Ent::V(x) => {
                    let _ = writeln!(out, "                let {y} = aot::not_n({x});");
                }
            }
            v.stack.push(Ent::N(y));
        }
        // A type path, resource or other non-scalar constant (aot-8).
        Fast::PushConst => {
            let x = v.fresh();
            let _ = writeln!(out, "                let {x} = aot::const_value(cx, {pc});");
            v.stack.push(Ent::V(x));
        }
        Fast::IsText if n >= 1 => {
            let y = v.fresh();
            match v.stack.pop().unwrap() {
                Ent::N(_) => {
                    let _ = writeln!(out, "                let {y}: f32 = 0.0;");
                }
                Ent::V(x) => {
                    let _ = writeln!(out, "                let {y} = aot::text_n({x});");
                }
            }
            v.stack.push(Ent::N(y));
        }
        // The Cache register's save stack (aot-8): the operand stack is untouched, so values stay in hand.
        Fast::PushCache => {
            let _ = writeln!(out, "                aot::push_cache(cx);");
        }
        Fast::PopCache => {
            let _ = writeln!(out, "                if !aot::pop_cache(cx) {};", Virt::deopt(&v.stack, pc));
            v.settle(out, pc);
        }
        // The test flag as a number (aot-8): the frame's register, which every `Test` in hand writes too.
        Fast::GetFlag => {
            let y = v.fresh();
            let _ = writeln!(out, "                let {y}: f32 = if aot::flag(cx.fib) {{ 1.0 }} else {{ 0.0 }};");
            v.stack.push(Ent::N(y));
        }
        Fast::IsNull if n >= 1 => {
            let y = v.fresh();
            match v.stack.pop().unwrap() {
                Ent::N(_) => {
                    let _ = writeln!(out, "                let {y}: f32 = 0.0;");
                }
                Ent::V(x) => {
                    let _ = writeln!(out, "                let {y} = aot::null_n({x});");
                }
            }
            v.stack.push(Ent::N(y));
        }
        Fast::Pop if n >= 1 => match v.stack.pop().unwrap() {
            Ent::N(_) => {}
            Ent::V(x) => {
                let _ = writeln!(out, "                aot::discard(cx, {x});");
                v.settle(out, pc);
            }
        },
        // A direct field read (aot-5) with the value in hand: the receiver is the local, argument, `src` or Cache register.
        Fast::GetSrcField { .. } | Fast::GetLocalField { .. } | Fast::GetArgField { .. } | Fast::GetCacheField { .. } if DIRECT.with(|d| d.borrow().contains_key(&pc)) => {
            let slot = DIRECT.with(|d| d.borrow()[&pc]);
            let (r, i) = match *f {
                Fast::GetSrcField { .. } => (0, 0),
                Fast::GetLocalField { local, .. } => (1, local),
                Fast::GetArgField { arg, .. } => (2, arg),
                _ => (3, 0),
            };
            let x = v.fresh();
            if NUMBER_SITES.with(|d| d.borrow().contains(&pc)) {
                // A field the table proves holds only numbers or null (aot-8): read as a number (a null fails the check).
                let _ = writeln!(out, "                let {x} = match aot::field_num::<H, {r}>(cx, {i}, {slot}) {{ Some(n) => n, None => {} }};", Virt::deopt(&v.stack, pc));
                v.stack.push(Ent::N(x));
            } else {
                let _ = writeln!(out, "                let {x} = match aot::field_in_hand::<H, {r}>(cx, {i}, {slot}) {{ Some(v) => v, None => {} }};", Virt::deopt(&v.stack, pc));
                v.stack.push(Ent::V(x));
            }
            v.settle(out, pc);
        }
        // A direct field write (aot-5) of the value in hand (aot-8): stored into the slot without the stack.
        Fast::SetSrcField { .. } | Fast::SetLocalField { .. } | Fast::SetCacheField { .. } if n >= 1 && DIRECT.with(|d| d.borrow().contains_key(&pc)) => {
            let slot = DIRECT.with(|d| d.borrow()[&pc]);
            let (r, i) = match *f {
                Fast::SetSrcField { .. } => (0, 0),
                Fast::SetLocalField { local, .. } => (1, local),
                _ => (3, 0),
            };
            let val = match v.stack.pop().unwrap() {
                Ent::N(x) => format!("Value::Num({x})"),
                Ent::V(x) => x,
            };
            let _ = writeln!(out, "                if let Err(w) = aot::field_put::<H, {r}>(cx, {pc}, {i}, {slot}, {val}) {{ {}aot::push_v(cx.fib, w); return aot::deopt(cx, {pc}); }}", Virt::pushes(&v.stack));
            v.settle(out, pc);
        }
        // A statement boundary with values in hand (none: the `line` helper, which runs a due pass in place).
        Fast::Line if n >= 1 => {
            let _ = writeln!(out, "                if aot::line_marks(cx) {{ {}aot::set_pc(cx.fib, {m}); if aot::settle(cx) != aot::FALL {{ return aot::LEAVE; }} return {m}; }}", Virt::pushes(&v.stack), m = pc + 1);
        }
        _ => return false,
    }
    let _ = writeln!(out, "                // {pc}: {f:?} (in hand)");
    v.dirty = true;
    true
}

/// One instruction. Returns `false` when it ends the arm (a jump, a return).
///
/// Every instruction is one call into `aot.rs` (the loop's work around it and the operation, out of line, one small function
/// per decoded variant), so a call site is a few bytes; only number runs (`emit_virtual`) are written inline. A `Nop` has no
/// code (the next instruction's helper does the reclaim check and moves the pc, as the interpreter does before it), except the
/// code's last.
fn emit_insn(out: &mut String, v: &mut Virt, pc: usize, g0: usize, f: &Fast, last: bool) -> bool {
    let flag = v.flag.take();
    // Every check in a run repeats the pushes of the values in hand (its deopt), so the code grows with their square: a list of
    // 472 text constants was 110,000 pushes in one function and over 27 GB of rustc. Past `MAX_IN_HAND` they go to the fiber's
    // stack (the ops after read it there, as the interpreter's do).
    if v.stack.len() >= MAX_IN_HAND {
        v.flush(out, pc);
    }
    if emit_virtual(out, v, pc, f) {
        return true;
    }
    // `SetCacheJmpIfNull` of a value in hand (aot-8): the value becomes the Cache register, a null jumps. The rest of the hand is
    // pushed first (the op's target reads the fiber's stack), the frame's pc is where the op goes, then the pass check.
    if let (Fast::SetCacheJz { t, keep }, false) = (*f, v.stack.is_empty()) {
        let top = v.stack.pop().unwrap();
        v.flush(out, pc);
        let val = match top {
            Ent::N(x) => format!("Value::Num({x})"),
            Ent::V(x) => x,
        };
        let _ = writeln!(out, "                let j = aot::set_cache_v(cx, {val}, {keep});");
        let _ = writeln!(out, "                aot::set_pc(cx.fib, if j {{ {t} }} else {{ {} }});", pc + 1);
        let _ = writeln!(out, "                if aot::settle(cx) != aot::FALL {{ return aot::LEAVE; }}");
        let _ = writeln!(out, "                if j {{");
        goto(out, pc, t as usize, g0);
        let _ = writeln!(out, "                }}");
        return true;
    }
    v.flush(out, pc);
    if matches!(f, Fast::Nop) && !last {
        return true;
    }
    emit_one(out, pc, g0, f, flag)
}

/// The call for one instruction at `pc` (not part of a number run). Returns `false` when it ends the arm.
fn emit_one(out: &mut String, pc: usize, g0: usize, f: &Fast, flag: Option<String>) -> bool {
    let tag = aot::fast_tag(f);
    if !inline(f) {
        OUT_OF_LINE.with(|o| o.borrow_mut().push((pc, tag)));
    }
    if kind_of(f) == Kind::Return {
        let _ = writeln!(out, "                return aot::xk::<H, {tag}, 3>(cx, {pc});");
        return false;
    }
    if !inline(f) {
        if let Some(slot) = DIRECT.with(|d| d.borrow().get(&pc).copied()) {
            // A direct field site (aot-5): the receiver's class is proven and the layout gives the slot.
            let (r, i, write) = match *f {
                Fast::GetSrcField { .. } => (0, 0, false),
                Fast::GetLocalField { local, .. } => (1, local, false),
                Fast::GetArgField { arg, .. } => (2, arg, false),
                Fast::GetCacheField { .. } => (3, 0, false),
                Fast::SetSrcField { .. } => (0, 0, true),
                Fast::SetLocalField { local, .. } => (1, local, true),
                Fast::SetCacheField { .. } => (3, 0, true),
                _ => unreachable!("direct site at a non-field form {f:?}"),
            };
            let helper = if write { "field_set" } else { "field_get" };
            straight(out, &format!("aot::{helper}::<H, {r}, {tag}>(cx, {pc}, {i}, {slot})"));
            return true;
        }
        match kind_of(f) {
            Kind::Straight => straight(out, &format!("aot::xk::<H, {tag}, 0>(cx, {pc})")),
            Kind::Leave => moves(out, &format!("aot::xk::<H, {tag}, 1>(cx, {pc})"), g0),
            _ => moves(out, &format!("aot::xk::<H, {tag}, 2>(cx, {pc})"), g0),
        }
        return true;
    }
    match *f {
        // Only the code's last `Nop` gets here (`emit_insn`): it keeps its check, the implicit return after it runs none.
        Fast::Nop => straight(out, &format!("aot::nop(cx, {pc})")),
        Fast::Line => straight(out, &format!("aot::line(cx, {pc})")),
        Fast::GetLocal(i) => straight(out, &format!("aot::get_local(cx, {pc}, {i})")),
        Fast::GetArg(i) => straight(out, &format!("aot::get_arg(cx, {pc}, {i})")),
        Fast::SetLocal(i) => straight(out, &format!("aot::set_local(cx, {pc}, {i})")),
        Fast::PushNum(n) => straight(out, &format!("aot::push_num(cx, {pc}, f32::from_bits({:#x}))", n.to_bits())),
        Fast::PushNull => straight(out, &format!("aot::push_null(cx, {pc})")),
        Fast::Not => straight(out, &format!("aot::not(cx, {pc})")),
        Fast::Test => straight(out, &format!("aot::test(cx, {pc})")),
        Fast::Cmp(op) => straight(out, &format!("aot::cmp(cx, {pc}, {op:#x})")),
        Fast::Arith(op) => straight(out, &format!("aot::arith(cx, {pc}, {op:#x})")),
        Fast::GetSrc => straight(out, &format!("aot::get_src(cx, {pc})")),
        Fast::GetGlobal(_) => straight(out, &format!("aot::get_global(cx, {pc})")),
        Fast::PushStr(_) => straight(out, &format!("aot::push_str(cx, {pc})")),
        Fast::IsNull => straight(out, &format!("aot::is_null(cx, {pc})")),
        Fast::Pop => straight(out, &format!("aot::pop(cx, {pc})")),
        // A true (`||`) or false (`&&`) top jumps keeping it, else it is dropped: `t` or on.
        Fast::JmpOr(t) => moves(out, &format!("aot::jmp_or_and::<H, true>(cx, {pc}, {t})"), g0),
        Fast::JmpAnd(t) => moves(out, &format!("aot::jmp_or_and::<H, false>(cx, {pc}, {t})"), g0),
        // Jumps are written in place (aot-3): no call, no pc store; a backward one charges the budget as the loop does.
        Fast::Jmp(t) => {
            goto(out, pc, t as usize, g0);
            return false;
        }
        Fast::JmpBack(t) => {
            let _ = writeln!(out, "                if !aot::back_edge(cx.vm, cx.fib, cx.left) {{ return aot::spent(cx, {pc}, {t}); }}");
            goto(out, pc, t as usize, g0);
            return false;
        }
        Fast::Jz(t) | Fast::Jnz(t) => {
            let want = matches!(f, Fast::Jnz(_));
            // Right after a `Test` in hand the truth is in a local (the register holds it too).
            let read = flag.unwrap_or_else(|| "aot::flag(cx.fib)".to_string());
            let _ = writeln!(out, "                if {read} == {want} {{");
            if (t as usize) <= pc {
                let _ = writeln!(out, "                if !aot::back_edge(cx.vm, cx.fib, cx.left) {{ return aot::spent(cx, {pc}, {t}); }}");
            }
            goto(out, pc, t as usize, g0);
            let _ = writeln!(out, "                }}");
        }
        // `inline()` lists exactly the arms above.
        _ => unreachable!("no helper for {f:?}"),
    }
    true
}

/// Entry points per block function: a straight run with more resume points is split (deep labelled-block nesting is slow to
/// parse and compile).
const MAX_ENTRIES: usize = 32;

/// The Rust code for one proc body.
///
/// The code is cut at branch destinations into blocks, one function each (small functions keep the compile time linear in the
/// code size: one function with every arm in a `match` cost about 27 ms per instruction to compile). A block function can be
/// entered at any resume point inside it (the instruction after a call or an `exec`): it opens one labelled block per entry
/// and `break`s to the one asked for, so a call that stays in the frame falls through to the next instruction without going
/// back to the dispatcher. The body dispatches on the pc; a function returns the next pc, or `aot::LEAVE` to leave (the flow is
/// in the context).
pub fn emit_body(name: &str, code: &[Insn], fast: &[Fast]) -> String {
    let entries: Vec<usize> = resume_points(code, fast).into_iter().collect();
    let (proven_args, proven_locals) = PROVEN.with(|p| p.borrow().clone());
    let mut num_locals = number_locals(code, fast);
    num_locals.extend(proven_locals);
    let mut num_args = number_args(fast, &num_locals);
    num_args.extend(proven_args);
    let mut block_starts = BTreeSet::new();
    block_starts.insert(0usize);
    let mut ts = Vec::new();
    for insn in code {
        ts.clear();
        targets(insn, &mut ts);
        block_starts.extend(ts.iter().map(|t| *t as usize));
    }
    // Entries grouped into functions: a new one at each block start, or past MAX_ENTRIES.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for &e in &entries {
        match groups.last_mut() {
            Some(g) if !block_starts.contains(&e) && g.len() < MAX_ENTRIES => g.push(e),
            _ => groups.push(vec![e]),
        }
    }
    GROUPS.with(|m| {
        let mut m = m.borrow_mut();
        m.0 = name.to_string();
        m.1 = groups.iter().flat_map(|g| g.iter().map(move |e| (*e, g[0]))).collect();
    });
    let mut out = String::new();
    let sig = "cx: &mut aot::Cx<'_, H>, entry: usize";
    let _ = writeln!(out, "pub fn {name}<H: AotHost>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, code: &[Insn], fast: &[Fast], at: &mut usize, left: &mut u64) -> Flow {{");
    let _ = writeln!(out, "    let mut cx = aot::Cx::new(vm, host, fib, code, fast, at, left);");
    let _ = writeln!(out, "    let cx = &mut cx;");
    let _ = writeln!(out, "    let mut pc = cx.entry();");
    let _ = writeln!(out, "    if pc == aot::LEAVE {{ return cx.take_out(); }}");
    let _ = writeln!(out, "    loop {{");
    let _ = writeln!(out, "        pc = match pc {{");
    for g in &groups {
        let g0 = g[0];
        let pat = g.iter().map(|e| e.to_string()).collect::<Vec<_>>().join(" | ");
        let _ = writeln!(out, "            {pat} => {name}_{g0}(cx, pc),");
    }
    let _ = writeln!(out, "            _ => aot::fallback(cx, pc),");
    let _ = writeln!(out, "        }};");
    let _ = writeln!(out, "        if pc == aot::LEAVE {{ return cx.take_out(); }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    for (gi, g) in groups.iter().enumerate() {
        let g0 = g[0];
        let gend = groups.get(gi + 1).map(|n| n[0]).unwrap_or(code.len());
        let _ = writeln!(out, "#[inline(never)]\nfn {name}_{g0}<H: AotHost>({sig}) -> usize {{");
        // The loop is for a jump back to the function's own start (`after`, `goto`); every path through it returns.
        let _ = writeln!(out, "    let mut entry = entry;\n    'top: loop {{");
        // Labels outermost first: segment j (j >= 1) runs after block 's{j} closes.
        for j in (1..g.len()).rev() {
            let _ = writeln!(out, "    's{j}: {{");
        }
        if g.len() > 1 {
            let arms = g.iter().enumerate().skip(1).map(|(j, e)| format!("{e} => break 's{j},")).collect::<Vec<_>>().join(" ");
            let _ = writeln!(out, "    match entry {{ {g0} => {{}} {arms} _ => unreachable!() }}");
        }
        for (j, &s) in g.iter().enumerate() {
            if j > 0 {
                let _ = writeln!(out, "    }}");
            }
            let end = g.get(j + 1).copied().unwrap_or(gend);
            let mut open = true;
            let mut v = Virt { stack: Vec::new(), dirty: false, next: 0, num_locals: &num_locals, num_args: &num_args, flag: None };
            for pc in s..end {
                if !emit_insn(&mut out, &mut v, pc, g0, &fast[pc], pc + 1 == code.len()) {
                    open = false;
                    break;
                }
            }
            if open {
                v.flush(&mut out, end);
                if j + 1 == g.len() {
                    forward(&mut out, end);
                }
            }
        }
        let _ = writeln!(out, "    }}\n}}");
    }
    out
}

/// Which procs to generate.
pub enum Procs {
    All,
    /// Proc paths, one a line.
    Paths(BTreeSet<String>),
}

pub struct Generated {
    pub procs_seen: usize,
    pub bodies: usize,
    pub files: usize,
    pub instructions: usize,
    pub fields: FieldCounts,
    /// Every instruction a body runs through the helper table: (shape, pc, decoded tag, opcode), for `--ops-out`.
    pub out_of_line: Vec<(u64, usize, u8, u32)>,
    /// Bodies whose flow graph is not reducible (aot-10: structured Rust needs a state variable for them), with their shape's
    /// first proc path.
    pub irreducible: Vec<String>,
    /// Field sites not read or written directly, one tab-separated line each ([`nondirect_sites`]).
    pub nondirect: Vec<String>,
}

/// Whether a body's flow graph (instructions, branch targets, fall-through) is reducible: every edge to an instruction still on
/// the depth-first path from the entry goes to one that dominates its source, so the body is nested `loop`/`if` regions
/// (aot-10, structured emit). Fall-through is assumed after every instruction but an unconditional jump and a return, which can
/// only add edges: a body counted reducible is.
pub fn reducible(code: &[Insn], fast: &[Fast]) -> bool {
    let n = code.len();
    if n == 0 {
        return true;
    }
    let mut succ: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut ts = Vec::new();
    for pc in 0..n {
        ts.clear();
        targets(&code[pc], &mut ts);
        let mut s: Vec<usize> = ts.iter().map(|t| *t as usize).filter(|t| *t < n).collect();
        if !matches!(fast[pc], Fast::Jmp(_) | Fast::JmpBack(_) | Fast::Ret | Fast::End) && pc + 1 < n {
            s.push(pc + 1);
        }
        succ.push(s);
    }
    // Depth-first from the entry: post-order numbers and the retreating edges (to an instruction on the path).
    const NEW: u8 = 0;
    const ON: u8 = 1;
    const DONE: u8 = 2;
    let mut state = vec![NEW; n];
    let mut post = vec![usize::MAX; n];
    let mut order = Vec::with_capacity(n);
    let mut retreating = Vec::new();
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    state[0] = ON;
    while let Some(&mut (v, ref mut i)) = stack.last_mut() {
        if *i < succ[v].len() {
            let w = succ[v][*i];
            *i += 1;
            match state[w] {
                NEW => {
                    state[w] = ON;
                    stack.push((w, 0));
                }
                ON => retreating.push((v, w)),
                _ => {}
            }
        } else {
            state[v] = DONE;
            post[v] = order.len();
            order.push(v);
            stack.pop();
        }
    }
    // Immediate dominators (Cooper, Harvey, Kennedy) over the reached instructions.
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    for v in 0..n {
        if post[v] != usize::MAX {
            for &w in &succ[v] {
                preds[w].push(v);
            }
        }
    }
    let mut idom = vec![usize::MAX; n];
    idom[0] = 0;
    let mut changed = true;
    while changed {
        changed = false;
        for &v in order.iter().rev() {
            if v == 0 {
                continue;
            }
            let mut new = usize::MAX;
            for &p in &preds[v] {
                if idom[p] == usize::MAX {
                    continue;
                }
                new = if new == usize::MAX {
                    p
                } else {
                    let (mut a, mut b) = (p, new);
                    while a != b {
                        while post[a] < post[b] {
                            a = idom[a];
                        }
                        while post[b] < post[a] {
                            b = idom[b];
                        }
                    }
                    a
                };
            }
            if new != idom[v] {
                idom[v] = new;
                changed = true;
            }
        }
    }
    retreating.iter().all(|&(s, t)| {
        let mut x = s;
        loop {
            if x == t {
                return true;
            }
            if x == 0 {
                return false;
            }
            x = idom[x];
        }
    })
}

/// The variable name and whether it is a write, for the field forms a direct site can be.
fn field_form(f: &Fast) -> Option<(rustydream_image::StrId, bool)> {
    match *f {
        Fast::GetSrcField { name, .. } | Fast::GetLocalField { name, .. } | Fast::GetArgField { name, .. } | Fast::GetCacheField { name, .. } => Some((name, false)),
        Fast::SetSrcField { name, .. } | Fast::SetLocalField { name, .. } | Fast::SetCacheField { name, .. } => Some((name, true)),
        _ => None,
    }
}

/// What the generator reads from a type inference table (`runtime/docs/type_inference.md`, `crates/type-infer/src/table.rs`).
/// `R` rows: per `(proc path, shape, ordinal among procs of that path, pc)`, the class the receiver always is (or null). `P`
/// rows: per `(path, shape, ordinal)`, the kind bits of each argument and local (aot-7: a location proven to hold only numbers
/// is read as a number). `F` and `G` rows: the kind bits of each field (by the root type that declares it; the kind holds for
/// the root and every subtype) and each global (aot-8: a direct field or global proven to hold only numbers is read as one).
pub struct Receivers {
    rows: std::collections::HashMap<(String, u64, u32, u32), String>,
    kinds: std::collections::HashMap<(String, u64, u32), (Vec<u16>, Vec<u16>)>,
    fields: std::collections::HashMap<(String, String), u16>,
    globals: std::collections::HashMap<String, u16>,
}

/// The kind bits of a table kind (`0002`, `03ff;obj=any;ty=any`): four hex digits first.
fn kind_bits(k: &str) -> u16 {
    u16::from_str_radix(k.get(..4).unwrap_or(""), 16).unwrap_or(0xffff)
}

/// Kind bits of a number, and of null (`lattice.rs`: null 1, number 2, ...). Every local starts null, so a number local is
/// "number or null" in the table; a read that finds null fails its check and the instruction is interpreted.
const KIND_NUM: u16 = 0x0002;
const KIND_NULL: u16 = 0x0001;

impl Receivers {
    pub fn read(path: &Path) -> Result<Receivers, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !text.starts_with("#rustydream-type-infer 2") {
            return Err(format!("{}: not a version 2 type inference table", path.display()));
        }
        let mut rows = std::collections::HashMap::new();
        let mut kinds = std::collections::HashMap::new();
        let (mut fields, mut globals) = (std::collections::HashMap::new(), std::collections::HashMap::new());
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() == 6 && f[0] == "R" {
                let (Ok(shape), Ok(ord), Ok(pc)) = (u64::from_str_radix(f[2], 16), f[3].parse::<u32>(), f[4].parse::<u32>()) else {
                    return Err(format!("{}: bad receiver row: {line}", path.display()));
                };
                rows.insert((f[1].to_string(), shape, ord, pc), f[5].to_string());
            } else if f.len() == 9 && f[0] == "P" {
                let (Ok(shape), Ok(ord)) = (u64::from_str_radix(f[2], 16), f[3].parse::<u32>()) else {
                    return Err(format!("{}: bad proc row: {line}", path.display()));
                };
                let list = |c: &str| c.split(',').filter(|k| !k.is_empty()).map(kind_bits).collect::<Vec<u16>>();
                kinds.insert((f[1].to_string(), shape, ord), (list(f[7]), list(f[8])));
            } else if f.len() == 4 && f[0] == "F" {
                fields.insert((f[1].to_string(), f[2].to_string()), kind_bits(f[3]));
            } else if f.len() == 3 && f[0] == "G" {
                globals.insert(f[1].to_string(), kind_bits(f[2]));
            }
        }
        Ok(Receivers { rows, kinds, fields, globals })
    }

    /// Whether `name` on an object of `class` (a path) or any subtype holds only numbers or null: a row for the class or an
    /// ancestor (a row holds for its root and every subtype).
    fn number_field(&self, image: &ProgramImage, by_path: &std::collections::HashMap<String, usize>, class: &str, name: &str) -> bool {
        let mut t = by_path.get(class).copied();
        while let Some(i) = t {
            let d = &image.types[i];
            if let Some(k) = self.fields.get(&(image.text(d.path).to_string(), name.to_string())) {
                return *k & !KIND_NULL == KIND_NUM;
            }
            t = d.parent.map(|p| p.0 as usize);
        }
        false
    }

    /// The globals (image indices) the table proves hold only numbers or null.
    fn number_globals(&self, image: &ProgramImage) -> BTreeSet<u32> {
        image
            .global_keys()
            .iter()
            .enumerate()
            .filter(|(_, k)| self.globals.get(*k).is_some_and(|b| *b & !KIND_NULL == KIND_NUM))
            .map(|(i, _)| i as u32)
            .collect()
    }

    /// The arguments and locals of a proc the table proves hold only numbers or null (`None`: no row).
    fn numbers(&self, path: &str, shape: u64, ord: u32) -> Option<(BTreeSet<u32>, BTreeSet<u32>)> {
        let (a, l) = self.kinds.get(&(path.to_string(), shape, ord))?;
        let only = |v: &Vec<u16>| v.iter().enumerate().filter(|(_, k)| **k & !KIND_NULL == KIND_NUM).map(|(i, _)| i as u32).collect();
        Some((only(a), only(l)))
    }
}

/// Field sites of the generated bodies (aot-5, `runtime/docs/aot.md` "Fixed field positions"), counted once per body.
#[derive(Default, Debug)]
pub struct FieldCounts {
    /// Field reads and writes in the bodies (the decoded field forms).
    pub sites: usize,
    /// With a receiver row for every proc of the body's shape.
    pub proven: usize,
    /// Direct: proven, and the layout gives one slot for every proc of the shape.
    pub direct: usize,
    /// `src` sites whose proc's own type gives a slot: direct once a proc's `src` is proven to be its type (a typed
    /// `call(obj, proc)`), not counted in `direct`.
    pub src_by_owner: usize,
    /// Bodies with at least one direct site (pinned to the program).
    pub pinned_bodies: usize,
    /// Arguments and locals the table proves hold only numbers (aot-7), summed over the bodies.
    pub proven_numbers: usize,
    /// Direct field reads and global reads the table proves give only numbers or null (aot-8), summed over the bodies.
    pub number_fields: usize,
    pub number_globals: usize,
}

/// The direct field sites of proc `p`: pc to (slot, class path, variable name), and its `src` sites the owner's type would
/// resolve. Every site needs a receiver row ([`Receivers`]); a site the layout gives no slot for stays on the field cache.
fn direct_sites(image: &ProgramImage, layout: &aot::Layout, rows: &Receivers, fast: &[Fast], p: ProcId, shape: u64, ord: u32) -> (BTreeMap<usize, (u32, String, String, bool)>, BTreeSet<usize>, BTreeSet<usize>) {
    let d = &image.procs[p.index()];
    let path = d.path.map(|x| String::from_utf8_lossy(image.string(x)).into_owned()).unwrap_or_default();
    let owner = match d.owner {
        rustydream_image::ProcOwner::Type(t) => Some(t),
        _ => None,
    };
    let (mut direct, mut proven, mut by_owner) = (BTreeMap::new(), BTreeSet::new(), BTreeSet::new());
    for (pc, f) in fast.iter().enumerate() {
        let Some((name, write)) = field_form(f) else { continue };
        if matches!(f, Fast::GetSrcField { .. } | Fast::SetSrcField { .. }) && owner.is_some_and(|t| layout.direct(t, name, write).is_some()) {
            by_owner.insert(pc);
        }
        let Some(class) = rows.rows.get(&(path.clone(), shape, ord, pc as u32)) else { continue };
        proven.insert(pc);
        let Some(t) = layout.type_by_path(class) else { continue };
        if let Some(slot) = layout.direct(t, name, write) {
            direct.insert(pc, (slot, class.clone(), String::from_utf8_lossy(image.string(name)).into_owned(), write));
        }
    }
    (direct, proven, by_owner)
}

/// The field sites of proc `p` that its body does not read or write directly (`direct` is the shape's final set), one line each:
/// `path, proc index, pc, field, receiver type (when proven), reason` (`--field-sites-out`, for typing the fields that would make
/// them direct).
#[allow(clippy::too_many_arguments)]
fn nondirect_sites(image: &ProgramImage, layout: &aot::Layout, rows: &Receivers, fast: &[Fast], p: ProcId, shape: u64, ord: u32, direct: &BTreeMap<usize, (u32, String, String, bool)>, out: &mut Vec<String>) {
    let d = &image.procs[p.index()];
    let path = d.path.map(|x| String::from_utf8_lossy(image.string(x)).into_owned()).unwrap_or_default();
    for (pc, f) in fast.iter().enumerate() {
        let Some((name, write)) = field_form(f) else { continue };
        if direct.contains_key(&pc) {
            continue;
        }
        let field = String::from_utf8_lossy(image.string(name)).into_owned();
        let (class, why) = match rows.rows.get(&(path.clone(), shape, ord, pc as u32)) {
            None => (String::new(), "receiver unproven"),
            Some(class) => match layout.type_by_path(class) {
                None => (class.clone(), "receiver type not in the layout"),
                Some(t) => match layout.direct_or_why(t, name, write) {
                    Err(why) => (class.clone(), why),
                    Ok(_) => (class.clone(), "procs of the same shape disagree"),
                },
            },
        };
        out.push(format!("{path}\t{}\t{pc}\t{field}\t{}\t{class}\t{why}", p.0, if write { "write" } else { "read" }));
    }
}

/// The number of shard crates the bodies are written for (`crates/game-aot-s0` .. `-s63`, `runtime/docs/aot.md` "Building"). Each
/// shard is one rustc: at the full width (7,186 bodies, 160 MB of Rust) 8 shards were 20 MB and 3-9 GB of rustc each, so only
/// two fit in memory at once; 64 are about 2.5 MB each.
pub const SHARDS: usize = 64;

/// The shard of a body: a stable hash (FNV-1a) of its label, the path of the first proc of its shape, so a changed proc stays in
/// its shard (the shape hash changes with the proc's code and would move it) and rebuilds that one shard; only an emitter change
/// rewrites every shard.
fn shard_of(label: &str) -> usize {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in label.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    (h % SHARDS as u64) as usize
}

/// Generate bodies for the selected procs of every image into `out` (written fresh: old files removed). With `receivers`
/// (one image only: the table must be the one written for it), field sites whose receiver is proven read and write the slot
/// directly ([`direct_sites`]), and their bodies are pinned to the image's [`aot::program_fingerprint`].
pub fn generate(images: &[Arc<ProgramImage>], procs: &Procs, out: &Path, receivers: Option<&Receivers>) -> std::io::Result<Generated> {
    // shape -> (label, body text, paths, program fingerprint or 0, direct fields)
    let mut bodies: BTreeMap<u64, (String, String, BTreeSet<String>, u64, Vec<(String, String, u32, bool)>)> = BTreeMap::new();
    let mut seen = 0;
    let mut insns = 0;
    let mut counts = FieldCounts::default();
    let mut out_of_line = Vec::new();
    let mut irreducible = Vec::new();
    let mut nondirect = Vec::new();
    let receivers = receivers.filter(|_| images.len() == 1);
    for image in images {
        let mut vm = Vm::new(image.clone());
        // aot-5: for a table, every proc's shape and ordinal (a body serves every proc of its shape), the layout and the program.
        let pinning = receivers.map(|rows| {
            let shapes: Vec<u64> = (0..image.procs.len()).map(|i| shape_hash(image, ProcId(i as u32))).collect();
            let mut ordinal: std::collections::HashMap<Option<rustydream_image::StrId>, u32> = std::collections::HashMap::new();
            let ords: Vec<u32> = image.procs.iter().map(|d| {
                let o = ordinal.entry(d.path).or_insert(0);
                *o += 1;
                *o - 1
            }).collect();
            let mut by_shape: std::collections::HashMap<u64, Vec<u32>> = std::collections::HashMap::new();
            for (i, s) in shapes.iter().enumerate() {
                by_shape.entry(*s).or_default().push(i as u32);
            }
            let program = aot::program_fingerprint(image, &shapes);
            let by_path: std::collections::HashMap<String, usize> = image.types.iter().enumerate().map(|(i, d)| (image.text(d.path), i)).collect();
            let globals = rows.number_globals(image);
            (rows, aot::Layout::new(image.clone()), by_shape, ords, program, by_path, globals)
        });
        for (i, d) in image.procs.iter().enumerate() {
            if d.code.is_empty() {
                continue;
            }
            let path = d.path.map(|p| String::from_utf8_lossy(image.string(p)).into_owned()).unwrap_or_default();
            if let Procs::Paths(set) = procs {
                if !set.contains(&path) {
                    continue;
                }
            }
            seen += 1;
            let p = ProcId(i as u32);
            let shape = shape_hash(image, p);
            if let Some(e) = bodies.get_mut(&shape) {
                e.2.insert(path);
                continue;
            }
            let fast = vm.aot_decoded(p);
            insns += d.code.len();
            if !reducible(&d.code, &fast) {
                irreducible.push(path.clone());
            }
            // Direct sites: those every proc of this shape proves with the same slot.
            let mut direct: BTreeMap<usize, (u32, String, String, bool)> = BTreeMap::new();
            // Direct reads of fields the table proves hold only numbers or null (aot-8), for every proc of the shape.
            let mut num_fields: BTreeSet<usize> = BTreeSet::new();
            let mut num_globals: BTreeSet<usize> = BTreeSet::new();
            if let Some((rows, layout, by_shape, ords, _, by_path, globals)) = &pinning {
                let mut first = true;
                let (mut proven_all, mut owner_all): (BTreeSet<usize>, BTreeSet<usize>) = (BTreeSet::new(), BTreeSet::new());
                for &q in by_shape.get(&shape).map(Vec::as_slice).unwrap_or(&[]) {
                    let qf = vm.aot_decoded(ProcId(q));
                    let (dq, pq, oq) = direct_sites(image, layout, rows, &qf, ProcId(q), shape, ords[q as usize]);
                    let nq: BTreeSet<usize> = dq.iter().filter(|(_, (_, c, n, w))| !*w && rows.number_field(image, by_path, c, n)).map(|(pc, _)| *pc).collect();
                    let gq: BTreeSet<usize> = qf.iter().enumerate().filter(|(_, f)| matches!(f, Fast::GetGlobal(g) if globals.contains(g))).map(|(pc, _)| pc).collect();
                    if first {
                        (direct, proven_all, owner_all, num_fields, num_globals, first) = (dq, pq, oq, nq, gq, false);
                    } else {
                        direct.retain(|pc, (slot, _, _, _)| dq.get(pc).is_some_and(|e| e.0 == *slot));
                        proven_all.retain(|pc| pq.contains(pc));
                        owner_all.retain(|pc| oq.contains(pc));
                        num_fields.retain(|pc| nq.contains(pc));
                        num_globals.retain(|pc| gq.contains(pc));
                    }
                }
                num_fields.retain(|pc| direct.contains_key(pc));
                for &q in by_shape.get(&shape).map(Vec::as_slice).unwrap_or(&[]) {
                    let qf = vm.aot_decoded(ProcId(q));
                    nondirect_sites(image, layout, rows, &qf, ProcId(q), shape, ords[q as usize], &direct, &mut nondirect);
                }
                counts.number_fields += num_fields.len();
                counts.number_globals += num_globals.len();
                counts.sites += fast.iter().filter(|f| field_form(f).is_some()).count();
                counts.proven += proven_all.len();
                counts.direct += direct.len();
                counts.src_by_owner += owner_all.iter().filter(|pc| !direct.contains_key(pc)).count();
                if !direct.is_empty() {
                    counts.pinned_bodies += 1;
                }
            }
            // Proven number arguments and locals: those every proc of this shape proves.
            let mut proven: Option<(BTreeSet<u32>, BTreeSet<u32>)> = None;
            if let Some((rows, _, by_shape, ords, ..)) = &pinning {
                for &q in by_shape.get(&shape).map(Vec::as_slice).unwrap_or(&[]) {
                    let qd = &image.procs[q as usize];
                    let qpath = qd.path.map(|x| String::from_utf8_lossy(image.string(x)).into_owned()).unwrap_or_default();
                    let got = rows.numbers(&qpath, shape, ords[q as usize]).unwrap_or_default();
                    proven = Some(match proven {
                        None => got,
                        Some((a, l)) => (a.intersection(&got.0).copied().collect(), l.intersection(&got.1).copied().collect()),
                    });
                }
            }
            let proven = proven.unwrap_or_default();
            counts.proven_numbers += proven.0.len() + proven.1.len();
            PROVEN.with(|m| *m.borrow_mut() = proven);
            DIRECT.with(|m| *m.borrow_mut() = direct.iter().map(|(pc, (slot, _, _, _))| (*pc, *slot)).collect());
            NUMBER_SITES.with(|m| *m.borrow_mut() = num_fields.union(&num_globals).copied().collect());
            let text = emit_body(&format!("b_{shape:016x}"), &d.code, &fast);
            OUT_OF_LINE.with(|o| out_of_line.extend(o.borrow_mut().drain(..).map(|(pc, tag)| (shape, pc, tag, d.code[pc].opcode))));
            DIRECT.with(|m| m.borrow_mut().clear());
            NUMBER_SITES.with(|m| m.borrow_mut().clear());
            let program = if direct.is_empty() { 0 } else { pinning.as_ref().map_or(0, |p| p.4) };
            let mut fields: Vec<(String, String, u32, bool)> = direct.into_values().map(|(slot, c, n, w)| (c, n, slot, w)).collect();
            fields.sort();
            fields.dedup();
            bodies.insert(shape, (path.clone(), text, [path].into_iter().collect(), program, fields));
        }
    }
    if receivers.is_some() {
        eprintln!(
            "aot-gen: field sites {}, receiver proven {}, direct {} ({} bodies pinned to the program); src sites the proc's own type would resolve: {} more; number-proven arguments and locals {}, direct field reads {}, global reads {}",
            counts.sites, counts.proven, counts.direct, counts.pinned_bodies, counts.src_by_owner, counts.proven_numbers, counts.number_fields, counts.number_globals
        );
    }
    std::fs::create_dir_all(out)?;
    // Files are written only when their text changed (cargo rebuilds game-aot on any change), and old ones not written now go.
    let mut written: BTreeSet<std::path::PathBuf> = BTreeSet::new();
    let mut write = |name: String, text: String| -> std::io::Result<()> {
        let p = out.join(name);
        if std::fs::read_to_string(&p).ok().as_deref() != Some(text.as_str()) {
            std::fs::write(&p, text)?;
        }
        written.insert(p);
        Ok(())
    };
    let all: Vec<(&u64, &(String, String, BTreeSet<String>, u64, Vec<(String, String, u32, bool)>))> = bodies.iter().collect();
    let mut shards: Vec<Vec<_>> = vec![Vec::new(); SHARDS];
    for e in &all {
        shards[shard_of(&e.1.0)].push(*e);
    }
    let mut index = String::new();
    // Every shard file is written, empty or not: the shard crate's build script turns its bodies on when its file exists.
    for (k, shard) in shards.iter().enumerate() {
        let mut f = String::new();
        let _ = writeln!(f, "// Generated by aot-gen (runtime/docs/aot.md): build output, not committed. Shard {k} of {SHARDS}, {} bodies.", shard.len());
        let _ = writeln!(f, "use rustydream_bvm::aot::{{self, AotHost, Entry, Fast, Flow, Insn}};\nuse rustydream_bvm::{{Fiber, Value, Vm}};\n");
        let _ = writeln!(f, "pub fn push<H: AotHost>(v: &mut Vec<Entry<H>>) {{");
        for (shape, (label, _, _, program, fields)) in shard.iter() {
            let fl = fields.iter().map(|(c, n, s, w)| format!("({c:?}, {n:?}, {s}, {w})")).collect::<Vec<_>>().join(", ");
            let _ = writeln!(f, "    v.push(Entry {{ label: {label:?}, shape: {shape:#x}, program: {program:#x}, fields: &[{fl}], body: b_{shape:016x}::<H>, native: None, spawns: &[] }});");
        }
        let _ = writeln!(f, "}}\n");
        for (shape, (_, text, paths, _, _)) in shard.iter() {
            let _ = writeln!(f, "// {}", paths.iter().take(4).cloned().collect::<Vec<_>>().join(" | "));
            f.push_str(text);
            f.push('\n');
            let _ = writeln!(index, "{shape:016x} s{k} {}", paths.iter().cloned().collect::<Vec<_>>().join(" "));
        }
        write(format!("s{k}.rs"), f)?;
    }
    write("index.txt".into(), index)?;
    for e in std::fs::read_dir(out)? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "rs" || x == "txt") && !written.contains(&p) {
            std::fs::remove_file(&p)?;
        }
    }
    Ok(Generated { procs_seen: seen, bodies: all.len(), files: SHARDS, instructions: insns, fields: counts, out_of_line, irreducible, nondirect })
}
