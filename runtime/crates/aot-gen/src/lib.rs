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
use rustydream_bvm::aot::{Fast, shape_hash};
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
        Fast::Jmp(_) | Fast::JmpBack(_) | Fast::Jnz(_) | Fast::Jz(_) | Fast::JmpOr(_) | Fast::JmpAnd(_) | Fast::ForRangeLocal { .. } => Kind::Jump,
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

/// `Flow` handling after an op of kind `Jump` or `Leave` (the op's flow is in `fl`).
fn after(out: &mut String, jump: bool) {
    let _ = writeln!(
        out,
        "                match aot::after(vm, fib, left, depth, fl, {jump}) {{ aot::Next::Fall => {{}} aot::Next::Goto => return Ok(aot::pc(fib)), aot::Next::Leave(x) => return Err(x) }}"
    );
}

/// An op that names image ids: its operands come from the decoded form; a different form there (it cannot be, the shape
/// matched) is interpreted.
fn from_fast(out: &mut String, pc: usize, pattern: &str, call: &str, kind: Kind) {
    let _ = writeln!(out, "                let fl = match fast[{pc}] {{ {pattern} => {call}, f => aot::step_one(vm, host, fib, &code[{pc}], f) }};");
    // A form other than the generated one may jump: dispatch on the pc.
    match kind {
        Kind::Straight => {
            let _ = writeln!(out, "                if !matches!(fast[{pc}], {pattern}) {{ match aot::after(vm, fib, left, depth, fl, true) {{ aot::Next::Leave(x) => return Err(x), _ => return Ok(aot::pc(fib)) }} }}");
            let _ = writeln!(out, "                if let f @ Flow::Out(_) = fl {{ return Err(f); }}");
        }
        Kind::Leave => after(out, false),
        Kind::Jump => after(out, true),
        Kind::Return => {
            let _ = writeln!(out, "                return Err(fl);");
        }
    }
}

fn straight(out: &mut String, call: &str) {
    let _ = writeln!(out, "                if let f @ Flow::Out(_) = {call} {{ return Err(f); }}");
}

/// Ops whose method is written inline into the body (cheap and frequent); the rest are one call to `aot::step_one`. Inlining
/// every op made the compile cost about 70 ms per generated instruction.
fn inline(f: &Fast) -> bool {
    // `AOT_GEN_INLINE=0`: jumps only (the compile-cost floor of the scaffolding; for measuring).
    if std::env::var("AOT_GEN_INLINE").is_ok_and(|v| v == "0") {
        return matches!(f, Fast::Nop | Fast::Jmp(_) | Fast::JmpBack(_) | Fast::Jz(_) | Fast::Jnz(_));
    }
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
    )
}

/// One instruction. Returns `false` when it ends the arm (a jump, a return).
fn emit_insn(out: &mut String, pc: usize, insn: &Insn, f: &Fast) -> bool {
    let _ = writeln!(out, "                // {pc}: opcode {:#x} {:?}", insn.opcode, f);
    let _ = writeln!(out, "                if aot::due(vm, host, fib) {{ return Err(Flow::Out(Ok(Step::Next))); }}");
    let _ = writeln!(out, "                *at = {pc}; aot::set_pc(fib, {});", pc + 1);
    if !inline(f) {
        // One call to the interpreter's own step (not inlined): the arm still saves the dispatch and the loop around it.
        let _ = writeln!(out, "                let fl = aot::step_one(vm, host, fib, &code[{pc}], fast[{pc}]);");
        match kind_of(f) {
            Kind::Straight => {
                let _ = writeln!(out, "                if let f @ Flow::Out(_) = fl {{ return Err(f); }}");
            }
            Kind::Leave => after(out, false),
            Kind::Jump => after(out, true),
            Kind::Return => {
                let _ = writeln!(out, "                return Err(fl);");
                return false;
            }
        }
        return true;
    }
    match *f {
        Fast::Nop => {}
        Fast::Line => {
            let _ = writeln!(out, "                vm.op_line(host, fib);");
        }
        Fast::GetLocal(i) => straight(out, &format!("aot::get_local(vm, host, fib, {i})")),
        Fast::GetArg(i) => straight(out, &format!("aot::get_arg(vm, host, fib, {i})")),
        Fast::GetDot => straight(out, "vm.op_get_dot(host, fib)"),
        Fast::GetSrc => straight(out, "vm.op_get_src(host, fib)"),
        Fast::SetLocal(i) => straight(out, &format!("aot::set_local(vm, host, fib, {i})")),
        Fast::SetArg(i) => straight(out, &format!("vm.op_set_arg(host, fib, {i})")),
        Fast::SetDot => straight(out, "vm.op_set_dot(host, fib)"),
        Fast::GetGlobal(_) => from_fast(out, pc, "Fast::GetGlobal(g)", "vm.op_get_global(host, fib, g)", Kind::Straight),
        Fast::SetGlobal(_) => from_fast(out, pc, "Fast::SetGlobal(g)", "vm.op_set_global(host, fib, g)", Kind::Straight),
        Fast::GetLocalField { .. } => from_fast(out, pc, "Fast::GetLocalField { local, name, site }", "vm.op_get_local_field(host, fib, local, name, site)", Kind::Straight),
        Fast::GetArgField { .. } => from_fast(out, pc, "Fast::GetArgField { arg, name, site }", "vm.op_get_arg_field(host, fib, arg, name, site)", Kind::Straight),
        Fast::GetSrcField { .. } => from_fast(out, pc, "Fast::GetSrcField { name, site }", "vm.op_get_src_field(host, fib, name, site)", Kind::Straight),
        Fast::GetCacheField { .. } => from_fast(out, pc, "Fast::GetCacheField { name, site }", "vm.op_get_cache_field(host, fib, name, site)", Kind::Straight),
        Fast::SetLocalField { .. } => from_fast(out, pc, "Fast::SetLocalField { local, name, site }", &format!("vm.op_set_local_field(host, fib, &code[{pc}], local, name, site)"), Kind::Straight),
        Fast::SetSrcField { .. } => from_fast(out, pc, "Fast::SetSrcField { name, site }", &format!("vm.op_set_src_field(host, fib, &code[{pc}], name, site)"), Kind::Straight),
        Fast::SetCacheField { .. } => from_fast(out, pc, "Fast::SetCacheField { name, site }", &format!("vm.op_set_cache_field(host, fib, &code[{pc}], name, site)"), Kind::Straight),
        Fast::PushStr(_) => from_fast(out, pc, "Fast::PushStr(s)", "vm.op_push_str(fib, s)", Kind::Straight),
        Fast::CallMethod { .. } => from_fast(out, pc, "Fast::CallMethod { recv, n, idx, site }", &format!("vm.op_call_method(host, fib, &code[{pc}], recv, n, idx, site)"), Kind::Leave),
        Fast::CallGlob { .. } => from_fast(out, pc, "Fast::CallGlob { proc, n }", "vm.op_call_glob(host, fib, proc, n)", Kind::Leave),
        Fast::PushNum(n) => straight(out, &format!("aot::push_num(fib, f32::from_bits({:#x}))", n.to_bits())),
        Fast::Test => straight(out, "aot::test(fib)"),
        Fast::PushNull => straight(out, "Vm::op_push_null(fib)"),
        Fast::Not => straight(out, "Vm::op_not(fib)"),
        Fast::IsNull => straight(out, "Vm::op_is_null(fib)"),
        Fast::Pop => straight(out, "vm.op_pop(host, fib)"),
        Fast::PopN(n) => straight(out, &format!("Vm::op_pop_n(fib, {n})")),
        Fast::Teq => straight(out, "Vm::op_teq(fib)"),
        Fast::Tne => straight(out, "Vm::op_tne(fib)"),
        Fast::Cmp(op) => straight(out, &format!("aot::cmp(vm, host, fib, {op:#x})")),
        Fast::Arith(op) => straight(out, &format!("aot::arith(vm, host, fib, {op:#x})")),
        Fast::Check2 => straight(out, "Vm::op_check2(fib)"),
        Fast::IsType => straight(out, "vm.op_is_type(host, fib)"),
        Fast::Jmp(t) => {
            let _ = writeln!(out, "                Vm::op_jmp(fib, {t}); return Ok({t});");
            return false;
        }
        Fast::JmpBack(t) => {
            let _ = writeln!(out, "                Vm::op_jmp_back(fib, {t}); if !aot::back_edge(vm, fib, left) {{ return Err(Flow::Out(Ok(Step::Next))); }} return Ok({t});");
            return false;
        }
        Fast::Jnz(t) | Fast::Jz(t) | Fast::JmpOr(t) | Fast::JmpAnd(t) => {
            let name = match f {
                Fast::Jnz(_) => "op_jnz",
                Fast::Jz(_) => "op_jz",
                Fast::JmpOr(_) => "op_jmp_or",
                _ => "op_jmp_and",
            };
            let _ = writeln!(out, "                let fl = Vm::{name}(fib, {t});");
            after(out, true);
        }
        Fast::ForRangeLocal { exit, local } => {
            let _ = writeln!(out, "                let fl = vm.op_for_range_local(host, fib, &code[{pc}], {exit}, {local});");
            after(out, true);
        }
        Fast::IncLocal { local, op } => {
            let _ = writeln!(out, "                let fl = vm.op_inc_local(host, fib, &code[{pc}], {local}, {op:#x});");
            after(out, false);
        }
        Fast::AugLocal { local, op } => {
            let _ = writeln!(out, "                let fl = vm.op_aug_local(host, fib, &code[{pc}], {local}, {op:#x});");
            after(out, false);
        }
        Fast::ListGet => {
            let _ = writeln!(out, "                let fl = vm.op_list_get(host, fib, &code[{pc}]);");
            after(out, false);
        }
        Fast::ListSet => {
            let _ = writeln!(out, "                let fl = vm.op_list_set(host, fib, &code[{pc}]);");
            after(out, false);
        }
        Fast::Generic => {
            let _ = writeln!(out, "                let fl = vm.op_generic(host, fib, &code[{pc}]);");
            after(out, false);
        }
        Fast::Ret => {
            let _ = writeln!(out, "                return Err(vm.op_ret(host, fib));");
            return false;
        }
        Fast::End => {
            let _ = writeln!(out, "                return Err(vm.op_end(host, fib));");
            return false;
        }
    }
    true
}

/// The Rust code for one proc body: one function per arm (small functions keep the compile time linear in the code size: one
/// function with every arm in a `match` cost about 27 ms per instruction to compile), and the body, which dispatches on the pc.
/// An arm returns `Ok(next pc)` or `Err(flow)` to leave.
pub fn emit_body(name: &str, code: &[Insn], fast: &[Fast]) -> String {
    let starts = resume_points(code, fast);
    let mut out = String::new();
    let sig = "vm: &mut Vm, host: &mut H, fib: &mut Fiber, code: &[Insn], fast: &[Fast], at: &mut usize, left: &mut u64, depth: usize";
    let ends: Vec<usize> = starts.iter().copied().collect();
    let _ = writeln!(out, "pub fn {name}<H: Host>(vm: &mut Vm, host: &mut H, fib: &mut Fiber, code: &[Insn], fast: &[Fast], at: &mut usize, left: &mut u64) -> Flow {{");
    let _ = writeln!(out, "    let depth = aot::depth(fib);");
    let _ = writeln!(out, "    let mut pc = aot::pc(fib);");
    let _ = writeln!(out, "    loop {{");
    let _ = writeln!(out, "        let r = match pc {{");
    for &s in &ends {
        let _ = writeln!(out, "            {s} => {name}_{s}(vm, host, fib, code, fast, at, left, depth),");
    }
    let _ = writeln!(
        out,
        "            _ => match aot::fallback(vm, host, fib, code, fast, pc, at, left, depth) {{ aot::Next::Leave(x) => Err(x), _ => Ok(aot::pc(fib)) }},"
    );
    let _ = writeln!(out, "        }};");
    let _ = writeln!(out, "        match r {{ Ok(p) => pc = p, Err(f) => return f }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    for (k, &s) in ends.iter().enumerate() {
        let end = ends.get(k + 1).copied().unwrap_or(code.len());
        let _ = writeln!(out, "#[inline(never)]\nfn {name}_{s}<H: Host>({sig}) -> Result<usize, Flow> {{");
        let mut open = true;
        for pc in s..end {
            if !emit_insn(&mut out, pc, &code[pc], &fast[pc]) {
                open = false;
                break;
            }
        }
        if open {
            let _ = writeln!(out, "                Ok({end})");
        }
        let _ = writeln!(out, "}}");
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
}

/// Generate bodies for the selected procs of every image into `out` (written fresh: old files removed).
pub fn generate(images: &[Arc<ProgramImage>], procs: &Procs, out: &Path, per_file: usize) -> std::io::Result<Generated> {
    // shape -> (label, body text, paths)
    let mut bodies: BTreeMap<u64, (String, String, BTreeSet<String>)> = BTreeMap::new();
    let mut seen = 0;
    let mut insns = 0;
    for image in images {
        let mut vm = Vm::new(image.clone());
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
            let text = emit_body(&format!("b_{shape:016x}"), &d.code, &fast);
            bodies.insert(shape, (path.clone(), text, [path].into_iter().collect()));
        }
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
    let all: Vec<(&u64, &(String, String, BTreeSet<String>))> = bodies.iter().collect();
    let chunks: Vec<_> = all.chunks(per_file.max(1)).collect();
    let mut index = String::new();
    let mut m = String::new();
    let _ = writeln!(m, "//! Generated by aot-gen (runtime/docs/aot.md): build output, not committed. {} bodies.", all.len());
    let _ = writeln!(m, "use rustydream_bvm::Host;\nuse rustydream_bvm::aot::Entry;\n");
    for k in 0..chunks.len() {
        let _ = writeln!(m, "mod g{k};");
    }
    let _ = writeln!(m, "\npub fn entries<H: Host>() -> Vec<Entry<H>> {{");
    let _ = writeln!(m, "    let mut v = Vec::with_capacity({});", all.len());
    for k in 0..chunks.len() {
        let _ = writeln!(m, "    g{k}::push(&mut v);");
    }
    let _ = writeln!(m, "    v\n}}");
    write("mod.rs".into(), m)?;
    for (k, chunk) in chunks.iter().enumerate() {
        let mut f = String::new();
        let _ = writeln!(f, "use rustydream_bvm::aot::{{self, Entry, Fast, Flow, Insn, Step}};\nuse rustydream_bvm::{{Fiber, Host, Vm}};\n");
        let _ = writeln!(f, "pub fn push<H: Host>(v: &mut Vec<Entry<H>>) {{");
        for (shape, (label, _, _)) in chunk.iter() {
            let _ = writeln!(f, "    v.push(Entry {{ label: {label:?}, shape: {shape:#x}, body: b_{shape:016x}::<H> }});");
        }
        let _ = writeln!(f, "}}\n");
        for (shape, (_, text, paths)) in chunk.iter() {
            let _ = writeln!(f, "// {}", paths.iter().take(4).cloned().collect::<Vec<_>>().join(" | "));
            f.push_str(text);
            f.push('\n');
            let _ = writeln!(index, "{shape:016x} g{k} {}", paths.iter().cloned().collect::<Vec<_>>().join(" "));
        }
        write(format!("g{k}.rs"), f)?;
    }
    write("index.txt".into(), index)?;
    for e in std::fs::read_dir(out)? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "rs" || x == "txt") && !written.contains(&p) {
            std::fs::remove_file(&p)?;
        }
    }
    Ok(Generated { procs_seen: seen, bodies: all.len(), files: chunks.len(), instructions: insns })
}
