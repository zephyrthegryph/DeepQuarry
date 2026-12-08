//! May-sleep analysis over a whole image (`runtime/docs/aot.md`, design section 3). A proc may sleep (suspend its caller)
//! when its body has a sleeping opcode (the interpreter's `Yield` rows and the blocking prompts), calls a proc by a run-time
//! name or path (`call()()`), or calls a name for which any definition in the image may sleep. Calls are by name (dispatch
//! may reach any definition of the name), except `CallGlob` (a global proc, one definition), `..()` (the definitions of the
//! proc's own name) and the implicit calls: `new` runs `New`, `del` runs `Del`, and an operator on an object runs an
//! `operator` proc. A fixed point over the name graph; the result is a sound "cannot sleep" for the procs it clears.

use std::collections::HashMap;

use rustydream_bvm::ops;
use rustydream_image::{Operand, ProcId, ProgramImage, StrId, VarRef};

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
    Proc(ProcId),
    /// Any proc whose name starts with `operator`.
    Operators,
}

fn var_calls(v: &VarRef, out: &mut Vec<Edge>, image: &ProgramImage) {
    match v {
        VarRef::SetCache(a, b) => {
            var_calls(a, out, image);
            var_calls(b, out, image);
        }
        VarRef::DynamicProc(s) => out.push(Edge::Name(*s)),
        VarRef::StaticProc(p) => match image.procs[p.index()].name {
            Some(n) => out.push(Edge::Name(n)),
            None => out.push(Edge::Proc(*p)),
        },
        _ => {}
    }
}

pub fn analyse(image: &ProgramImage) -> Analysis {
    let n = image.procs.len();
    let name_of = |s: &str| image.strings.iter().position(|x| x.as_slice() == s.as_bytes()).map(|i| StrId(i as u32));
    let new_name = name_of("New");
    let del_name = name_of("Del");
    let mut direct: Vec<Option<Reason>> = vec![None; n];
    let mut edges: Vec<Vec<Edge>> = Vec::with_capacity(n);
    for (i, d) in image.procs.iter().enumerate() {
        let mut e = Vec::new();
        for insn in &d.code {
            let row = ops::lookup(insn.opcode);
            let name = row.map(|r| r.name).unwrap_or("");
            if row.is_some_and(|r| r.flow == ops::Flow::Yield) || matches!(name, "Input" | "InputColor" | "PromptCheck" | "Alert" | "Shell") {
                direct[i] = Some(Reason::Opcode);
            }
            match name {
                "CallPath" | "CallName" | "CallPathArgList" | "CallNameArgList" => {
                    if direct[i].is_none() {
                        direct[i] = Some(Reason::Dynamic);
                    }
                }
                "CallParent" | "CallParentArgs" | "CallParentArgList" | "CallSelf" | "CallSelfArgs" | "CallSelfArgList" => match d.name {
                    Some(n) => e.push(Edge::Name(n)),
                    None => e.push(Edge::Proc(ProcId(i as u32))),
                },
                "New" | "NewArgList" => {
                    if let Some(n) = new_name {
                        e.push(Edge::Name(n));
                    }
                }
                "Del" => {
                    if let Some(n) = del_name {
                        e.push(Edge::Name(n));
                    }
                }
                "Add" | "Sub" | "Mul" | "Div" | "Mod" | "Tlt" | "Tgt" | "Tle" | "Tge" | "AugAdd" | "AugSub" | "ListGet" | "ListSet" => e.push(Edge::Operators),
                _ => {}
            }
            for o in &insn.operands {
                match o {
                    Operand::Proc(p) => e.push(Edge::Proc(*p)),
                    Operand::Var(v) => var_calls(v, &mut e, image),
                    _ => {}
                }
            }
        }
        edges.push(e);
    }
    // Definitions by name; the operator procs.
    let mut by_name: HashMap<StrId, Vec<usize>> = HashMap::new();
    let mut operators = Vec::new();
    for (i, d) in image.procs.iter().enumerate() {
        if let Some(nm) = d.name {
            by_name.entry(nm).or_default().push(i);
            if image.string(nm).starts_with(b"operator") {
                operators.push(i);
            }
        }
    }
    let mut may = direct;
    loop {
        let mut changed = false;
        let name_sleeps: HashMap<StrId, bool> = by_name.iter().map(|(k, v)| (*k, v.iter().any(|&i| may[i].is_some()))).collect();
        let ops_sleep = operators.iter().any(|&i| may[i].is_some());
        for i in 0..n {
            if may[i].is_some() {
                continue;
            }
            let hit = edges[i].iter().any(|e| match e {
                Edge::Name(s) => name_sleeps.get(s).copied().unwrap_or(false),
                Edge::Proc(p) => may[p.index()].is_some(),
                Edge::Operators => ops_sleep,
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
