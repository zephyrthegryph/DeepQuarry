//! May-sleep analysis over a whole image (`runtime/docs/aot.md`, design section 3). A proc may sleep (suspend its caller)
//! when its body has a sleeping opcode (the interpreter's `Yield` rows and the blocking prompts), calls a proc by a run-time
//! name or path (`call()()`), or calls a name for which any definition in the image may sleep. Calls are by name (dispatch
//! may reach any definition of the name), except `CallGlob` (a global proc, one definition), `..()` (the definitions of the
//! proc's own name) and the implicit calls: `new` runs `New`, `del` runs `Del`, and an operator on an object runs an
//! `operator` proc. A fixed point over the name graph; the result is a sound "cannot sleep" for the procs it clears.
//!
//! Where the receiver's type is known the name is narrowed (aot-8): `..()` reaches only the definitions on the proc's own type and
//! its ancestors; `.()` and a call on `src` (`src.f()`) reach the definitions on the proc's type, its ancestors and its subtypes
//! (an override on any subtype may be the one that runs). Every other call by name still reaches every definition. A constant
//! pushed in the same straight run names the target where the stack holds it: `new /x(...)` runs `/x`'s `New` chain,
//! `call(/proc/x)(...)` that proc, `call(obj, "name")(...)` that name; a proc path computed at run time reaches the definitions
//! of every name some path constant names. Operators: only the names the interpreter invokes (`INVOKED_OPERATORS`).

use std::collections::HashMap;

use rustydream_bvm::ops;
use rustydream_image::{Operand, ProcId, ProcOwner, ProgramImage, StrId, TypeId, VarRef};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Reason {
    /// A sleeping opcode in the body (`sleep`, a prompt, `shell`).
    Opcode,
    /// `call()()` by a run-time name or path.
    Dynamic,
    /// Calls a proc that may sleep (by name, `..()`, a global proc, `new`/`del`, an operator).
    Callee,
}

#[derive(Default)]
pub struct Analysis {
    /// By proc index: `None` cannot sleep.
    pub may_sleep: Vec<Option<Reason>>,
}

impl Analysis {
    pub fn cannot_sleep(&self, p: ProcId) -> bool {
        self.may_sleep.get(p.index()).is_some_and(|r| r.is_none())
    }

    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let mut c = (0, 0, 0, 0);
        for r in &self.may_sleep {
            match r {
                None => c.0 += 1,
                Some(Reason::Opcode) => c.1 += 1,
                Some(Reason::Dynamic) => c.2 += 1,
                Some(Reason::Callee) => c.3 += 1,
            }
        }
        c
    }

    pub fn summary(&self) -> String {
        let (none, op, dynamic, callee) = self.counts();
        format!(
            "may-sleep: {} procs, {none} cannot sleep, {} may: {op} sleeping opcode, {dynamic} call()() by run-time name, {callee} through a callee",
            self.may_sleep.len(),
            op + dynamic + callee
        )
    }
}

enum Edge {
    Name(StrId),
    /// The definitions of the name on the type and its ancestors (`..()`).
    Up(StrId, TypeId),
    /// The definitions of the name on the type, its ancestors and its subtypes (`.()`, `src.f()`).
    On(StrId, TypeId),
    Proc(ProcId),
    /// Any proc whose name starts with `operator`.
    Operators,
    /// A proc path computed at run time (`call(x)(...)`, `call(obj, x)(...)` with `x` a path value): any definition of a
    /// name some proc path constant in the image names (a path value is the only way to get one).
    Taken,
}

fn var_calls(v: &VarRef, out: &mut Vec<Edge>, image: &ProgramImage, own: Option<TypeId>) {
    match v {
        // `src.f()` in a proc of a type: the definitions an object of that type or a subtype can run.
        VarRef::SetCache(a, b) if own.is_some() && matches!(**a, VarRef::Src) && matches!(**b, VarRef::DynamicProc(_) | VarRef::StaticProc(_)) => {
            let t = own.unwrap();
            match **b {
                VarRef::DynamicProc(s) => out.push(Edge::On(s, t)),
                VarRef::StaticProc(p) => match image.procs[p.index()].name {
                    Some(n) => out.push(Edge::On(n, t)),
                    None => out.push(Edge::Proc(p)),
                },
                _ => unreachable!("guarded above"),
            }
        }
        VarRef::SetCache(a, b) => {
            var_calls(a, out, image, own);
            var_calls(b, out, image, own);
        }
        VarRef::DynamicProc(s) => out.push(Edge::Name(*s)),
        VarRef::StaticProc(p) => match image.procs[p.index()].name {
            Some(n) => out.push(Edge::Name(n)),
            None => out.push(Edge::Proc(*p)),
        },
        _ => {}
    }
}

/// A constant an instruction pushed: a type path (`new`), a proc path (`call(/proc/x)`), a text (`call(obj, "name")`).
#[derive(Clone, Copy)]
enum Known {
    Type(TypeId),
    Proc(ProcId),
    Str(StrId),
}

/// How many values an instruction pops or pushes, when its operands say (`None`: it depends on more).
fn stack_count(c: ops::Count, insn: &rustydream_image::Insn) -> Option<usize> {
    let word = |i: u8| match insn.operands.get(i as usize) {
        Some(Operand::Word(w)) => Some(*w as usize),
        _ => None,
    };
    Some(match c {
        ops::Count::N(k) => k as usize,
        ops::Count::Op(i) => word(i)?,
        ops::Count::OpPlus(i, k) => word(i)? + k as usize,
        ops::Count::Twice(i) => 2 * word(i)?,
        ops::Count::CallArgs(i) => match word(i)? {
            0xffff => 1,
            w => w,
        },
        ops::Count::Special => return None,
    })
}

/// The operator procs the interpreter runs for an operation on an object (`bvm` `user_proc` callers).
const INVOKED_OPERATORS: &[&str] = &[
    "operator+", "operator-", "operator*", "operator/", "operator%", "operator%%", "operator**", "operator&", "operator|", "operator^",
    "operator<<", "operator>>", "operator<", "operator>", "operator<=", "operator>=", "operator+=", "operator-=", "operator*=",
    "operator/=", "operator++", "operator--", "operator~", "operator[]", "operator[]=", "operator\"\"",
];

pub fn analyse(image: &ProgramImage) -> Analysis {
    let n = image.procs.len();
    let name_of = |s: &str| image.strings.iter().position(|x| x.as_slice() == s.as_bytes()).map(|i| StrId(i as u32));
    let new_name = name_of("New");
    let del_name = name_of("Del");
    let mut direct: Vec<Option<Reason>> = vec![None; n];
    let mut edges: Vec<Vec<Edge>> = Vec::with_capacity(n);
    let mut taken: Vec<ProcId> = Vec::new();
    for (i, d) in image.procs.iter().enumerate() {
        let mut e = Vec::new();
        let own = match d.owner {
            ProcOwner::Type(t) => Some(t),
            _ => None,
        };
        // The top of the operand stack as far as this straight run pushed it, with the constant type paths known (`new /x(...)`:
        // the type sits below the arguments). Below what the run pushed nothing is known.
        let mut jump_targets = std::collections::HashSet::new();
        for insn in &d.code {
            for o in &insn.operands {
                if let Operand::Target(t) = o {
                    jump_targets.insert(*t as usize);
                }
            }
        }
        let mut consts: Vec<Option<Known>> = Vec::new();
        for (pc, insn) in d.code.iter().enumerate() {
            if jump_targets.contains(&pc) {
                consts.clear();
            }
            let row = ops::lookup(insn.opcode);
            let name = row.map(|r| r.name).unwrap_or("");
            if row.is_some_and(|r| r.flow == ops::Flow::Yield) || matches!(name, "Input" | "InputColor" | "PromptCheck" | "Alert" | "Shell") {
                direct[i] = Some(Reason::Opcode);
            }
            // The value `d` below the top, when this run pushed a constant there.
            let below = |d: usize| if consts.len() > d { consts[consts.len() - 1 - d] } else { None };
            let argc = match insn.operands.first() {
                Some(Operand::Word(w)) => Some(*w as usize),
                _ => None,
            };
            match name {
                // `call(/proc/x)(...)` and `call(obj, "name")(...)` with the path or name a constant are calls of that proc or
                // name; a path or name computed at run time may be anything.
                "CallPath" | "CallName" | "CallPathArgList" | "CallNameArgList" => {
                    let depth = match name {
                        "CallPath" | "CallName" => argc,
                        _ => Some(1),
                    };
                    match (name, depth.and_then(below)) {
                        ("CallPath" | "CallPathArgList", Some(Known::Proc(p))) => e.push(Edge::Proc(p)),
                        ("CallName" | "CallNameArgList", Some(Known::Str(s))) => e.push(Edge::Name(s)),
                        ("CallPath" | "CallPathArgList", _) => e.push(Edge::Taken),
                        _ => {
                            if direct[i].is_none() {
                                direct[i] = Some(Reason::Dynamic);
                            }
                        }
                    }
                }
                "CallParent" | "CallParentArgs" | "CallParentArgList" => match (d.name, own) {
                    (Some(n), Some(t)) => e.push(Edge::Up(n, t)),
                    (Some(n), None) => e.push(Edge::Name(n)),
                    (None, _) => e.push(Edge::Proc(ProcId(i as u32))),
                },
                "CallSelf" | "CallSelfArgs" | "CallSelfArgList" => match (d.name, own) {
                    (Some(n), Some(t)) => e.push(Edge::On(n, t)),
                    (Some(n), None) => e.push(Edge::Name(n)),
                    (None, _) => e.push(Edge::Proc(ProcId(i as u32))),
                },
                // `new T(args)` with T a constant runs the `New` T has (its own or an ancestor's); anything else, every `New`.
                "New" | "NewArgList" => {
                    if let Some(n) = new_name {
                        let ty = if name == "New" { argc.and_then(below) } else { None };
                        match ty {
                            Some(Known::Type(t)) => e.push(Edge::Up(n, t)),
                            _ => e.push(Edge::Name(n)),
                        }
                    }
                }
                "Del" => {
                    if let Some(n) = del_name {
                        e.push(Edge::Name(n));
                    }
                }
                "Add" | "Sub" | "Mul" | "Div" | "Mod" | "Modulo" | "Pow" | "Band" | "Bor" | "Bxor" | "Bnot" | "LShift" | "RShift" | "Tlt" | "Tgt" | "Tle"
                | "Tge" | "AugAdd" | "AugSub" | "AugMul" | "AugDiv" | "Inc" | "Dec" | "ListGet" | "ListSet" | "Format" | "Output" | "OutputFormat" => {
                    e.push(Edge::Operators)
                }
                _ => {}
            }
            for o in &insn.operands {
                match o {
                    Operand::Proc(p) => e.push(Edge::Proc(*p)),
                    Operand::Var(v) => var_calls(v, &mut e, image, own),
                    _ => {}
                }
            }
            // The operand stack after the instruction: a `PushVal` of a type path is known, anything else pushes unknowns; an
            // instruction whose counts depend on more than its operands, or that leaves the straight run, forgets the stack.
            let pushed_type = match (insn.opcode, insn.operands.first()) {
                (0x60, Some(Operand::Value(v))) => match v.constant {
                    rustydream_image::Const::Type { ty, .. } => Some(Some(Known::Type(ty))),
                    rustydream_image::Const::Proc(p) => {
                        taken.push(p);
                        Some(Some(Known::Proc(p)))
                    }
                    rustydream_image::Const::Str(s) => Some(Some(Known::Str(s))),
                    _ => Some(None),
                },
                _ => None,
            };
            match (row, pushed_type) {
                (_, Some(t)) => consts.push(t),
                (Some(r), None) if r.flow == ops::Flow::Fall => match (stack_count(r.pops, insn), stack_count(r.pushes, insn)) {
                    (Some(po), Some(pu)) => {
                        consts.truncate(consts.len().saturating_sub(po));
                        consts.extend(std::iter::repeat_n(None, pu));
                    }
                    _ => consts.clear(),
                },
                _ => consts.clear(),
            }
        }
        edges.push(e);
    }
    // The procs a run-time path can reach: every definition of a name a path constant names (an override runs for its type).
    let taken_names: std::collections::HashSet<StrId> = taken.iter().filter_map(|p| image.procs[p.index()].name).collect();
    let taken_ids: std::collections::HashSet<ProcId> = taken.iter().copied().collect();
    let taken_procs: Vec<usize> = (0..n).filter(|&j| image.procs[j].name.is_some_and(|nm| taken_names.contains(&nm)) || taken_ids.contains(&ProcId(j as u32))).collect();
    // Definitions by name; the operator procs.
    let mut by_name: HashMap<StrId, Vec<usize>> = HashMap::new();
    let mut operators = Vec::new();
    for (i, d) in image.procs.iter().enumerate() {
        if let Some(nm) = d.name {
            by_name.entry(nm).or_default().push(i);
            if INVOKED_OPERATORS.iter().any(|o| image.string(nm) == o.as_bytes()) {
                operators.push(i);
            }
        }
    }
    // `a` is `t` or one of its ancestors.
    let is_ancestor = |a: TypeId, t: TypeId| {
        let mut c = Some(t);
        while let Some(x) = c {
            if x == a {
                return true;
            }
            c = image.types[x.index()].parent;
        }
        false
    };
    let owner = |i: usize| match image.procs[i].owner {
        ProcOwner::Type(t) => Some(t),
        _ => None,
    };
    let mut may = direct;
    loop {
        let mut changed = false;
        let name_sleeps: HashMap<StrId, bool> = by_name.iter().map(|(k, v)| (*k, v.iter().any(|&i| may[i].is_some()))).collect();
        // A sleeping definition of the name reachable from `t`: up the chain (`up`), or anywhere in `t`'s line (`!up`). A
        // definition with no owner type counts.
        let reach = |s: &StrId, t: TypeId, up: bool, may: &Vec<Option<Reason>>| {
            by_name.get(s).is_some_and(|defs| {
                defs.iter().any(|&j| {
                    may[j].is_some()
                        && match owner(j) {
                            Some(o) => is_ancestor(o, t) || (!up && is_ancestor(t, o)),
                            None => true,
                        }
                })
            })
        };
        let ops_sleep = operators.iter().any(|&i| may[i].is_some());
        let taken_sleep = taken_procs.iter().any(|&i| may[i].is_some());
        for i in 0..n {
            if may[i].is_some() {
                continue;
            }
            let hit = edges[i].iter().any(|e| match e {
                Edge::Name(s) => name_sleeps.get(s).copied().unwrap_or(false),
                Edge::Up(s, t) => name_sleeps.get(s).copied().unwrap_or(false) && reach(s, *t, true, &may),
                Edge::On(s, t) => name_sleeps.get(s).copied().unwrap_or(false) && reach(s, *t, false, &may),
                Edge::Proc(p) => may[p.index()].is_some(),
                Edge::Operators => ops_sleep,
                Edge::Taken => taken_sleep,
            });
            if hit {
                may[i] = Some(Reason::Callee);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    Analysis { may_sleep: may }
}
