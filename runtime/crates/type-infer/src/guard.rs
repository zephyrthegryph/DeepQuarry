//! The guard of a call whose proc is named at run time (`runtime/docs/typed_contracts.md` section 9, change 6).
//!
//! `call_named(D, name, ...)`, `call_named_list(D, name, L)`, `call_global_named(path, L)`, `call_named_admin(D, name, L)` and
//! `call_global_admin(path, L)`
//! (`code/engine/kernel/named_calls.dm`) are the one shared dispatch path of a call whose proc the code computes. Their guard refuses,
//! with a logged runtime, a name the code never takes as a value, a proc path the code never writes as a value, a named argument, and an
//! argument that does not fit its parameter's declared type. So a call through it reaches only the procs the generated tables list
//! (`callable_procs()` by name, `callable_paths()` by path; `tools/analyze/src/gens/callable_procs.rs`), each parameter taking only what
//! fits its declared type (and null). The interpreter models a call of one of those five procs at its call site with exactly that
//! (`Interp::guarded_call`), and never follows the dispatch procs' own `call()`.
//!
//! The tables are read from the generated part procs' code (`callable_procs_part_1()`, ...), so the model is the table the guard reads: `table["name"] = list(/T, list(/P1,
//! null, ...), ...)` and `table[/T/proc/x] = list(/P1, null, ...)`, the constants of each statement in push order.

use std::collections::{HashMap, HashSet};

use rustydream_image::{Const, Operand, ProgramImage};

use crate::lattice::PRIM;

/// One parameter's check: the declared type it must fit (a class id, or `PRIM | 40` for a list), or `None` (not checked).
pub type Sig = Vec<Option<u32>>;

#[derive(Default)]
pub struct Guard {
    /// `call_named`, `call_named_list`, `call_named_admin`, `call_global_admin`.
    pub named: Option<u32>,
    pub named_list: Option<u32>,
    /// `call_global_named(path, L)`: a global proc by path, guarded like `call_named_list`.
    pub global_named: Option<u32>,
    pub admin: Option<u32>,
    pub global_admin: Option<u32>,
    /// The dispatch procs: their own `call()` is modelled at their callers.
    pub home: HashSet<u32>,
    /// Callable name (`hier::name_key`) -> rows (defining type, its parameters' checks), most derived first.
    pub names: HashMap<Vec<u8>, Vec<(u32, Sig)>>,
    /// A proc or verb path the code writes as a value -> its parameters' checks.
    pub paths: HashMap<u32, Sig>,
    /// The plan dispatchers (`planned_dispatchers()`): their `call(x, name)` (`PLANNED_CALL()`) takes a name a proc-ref slot proved a
    /// `PROC_REF()` literal (the `proc_slots` lint), so it reaches only the procs of a callable name, with its arguments as given.
    pub planned: HashSet<u32>,
    /// The slot dispatchers (`slot_dispatchers()`): a planned dispatcher whose `PLANNED_CALL()` calls its own proc-ref slot
    /// (`safe_call()`) -> that slot's position (0-based). Its call is modelled at each call site, by the `PROC_REF()` the site gives.
    /// -> (the slot's position, the receiver's position: `None` when the receiver is the calling proc's src), both 0-based.
    /// and the arguments it passes (`None`: everything after the slot; else the positions of its own parameters), and the position of
    /// the list parameter it passes as `arglist(L)` (`with_actor(actor, target, proc_ref, list/call_args)`; `@4` in the table).
    pub slot_sites: HashMap<u32, (usize, Option<usize>, Option<Vec<usize>>, Option<usize>)>,
}

#[derive(Clone, Debug)]
enum Item {
    Text(Vec<u8>),
    Ty(Option<u32>),
    Proc(u32),
    List(Vec<Item>),
}

const NEW_LIST: u32 = 0x1a;
const PUSH_VAL: u32 = 0x60;

fn ty_of(it: &Item) -> Option<Option<u32>> {
    match it {
        Item::Ty(t) => Some(*t),
        _ => None,
    }
}

fn sig_of(items: &[Item]) -> Option<Sig> {
    items.iter().map(ty_of).collect()
}

/// The statements `table[key] = list(...)` of a generated table proc: (key, the list's items).
fn rows(image: &ProgramImage, p: usize) -> Vec<(Item, Vec<Item>)> {
    let mut out = Vec::new();
    let mut stack: Vec<Item> = Vec::new();
    for insn in &image.procs[p].code {
        if insn.opcode == NEW_LIST {
            let n = match insn.operands.first() {
                Some(Operand::Word(w)) => *w as usize,
                _ => 0,
            };
            if stack.len() < n {
                stack.clear();
                continue;
            }
            let items = stack.split_off(stack.len() - n);
            stack.push(Item::List(items));
            continue;
        }
        let konst = match (insn.opcode, insn.operands.first()) {
            (PUSH_VAL, Some(Operand::Value(v))) => Some(v.constant),
            _ => None,
        };
        if let Some(c) = konst {
            match c {
                Const::Str(s) => stack.push(Item::Text(image.string(s).to_vec())),
                Const::Type { ty, .. } => stack.push(Item::Ty(Some(ty.0))),
                Const::Primitive(t) => stack.push(Item::Ty(Some(PRIM | t as u32))),
                Const::Null => stack.push(Item::Ty(None)),
                Const::Proc(q) => stack.push(Item::Proc(q.0)),
                _ => stack.clear(),
            }
            continue;
        }
        // Any other instruction: the store of a row, when a key and a list are the last two values pushed.
        if stack.len() >= 2 {
            let b = stack[stack.len() - 1].clone();
            let a = stack[stack.len() - 2].clone();
            let row = match (a, b) {
                (k @ (Item::Text(_) | Item::Proc(_)), Item::List(l)) | (Item::List(l), k @ (Item::Text(_) | Item::Proc(_))) => Some((k, l)),
                _ => None,
            };
            if let Some(r) = row {
                out.push(r);
                stack.clear();
            }
        }
    }
    out
}

impl Guard {
    pub fn new(image: &ProgramImage) -> Guard {
        let mut g = Guard::default();
        let mut by_path: HashMap<String, usize> = HashMap::new();
        for (i, d) in image.procs.iter().enumerate() {
            if let Some(s) = d.path {
                by_path.insert(String::from_utf8_lossy(image.string(s)).into_owned(), i);
            }
        }
        let find = |name: &str| by_path.get(&format!("/proc/{name}")).map(|&i| i as u32);
        g.named = find("call_named");
        g.named_list = find("call_named_list");
        g.global_named = find("call_global_named");
        g.admin = find("call_named_admin");
        g.global_admin = find("call_global_admin");
        g.home = [g.named, g.named_list, g.global_named, g.admin, g.global_admin].into_iter().flatten().collect();
        // Each table is built by its part procs `<table>_part_<n>(table)`, in order (a later row of a name replaces an earlier one).
        let parts = |table: &str| (1..).map_while(|n| find(&format!("{table}_part_{n}"))).flat_map(|t| rows(image, t as usize)).collect::<Vec<_>>();
        {
            for (k, l) in parts("callable_procs") {
                let Item::Text(name) = k else { continue };
                let mut rs = Vec::new();
                for pair in l.chunks(2) {
                    if let [Item::Ty(Some(ty)), Item::List(ps)] = pair {
                        if let Some(sig) = sig_of(ps) {
                            rs.push((*ty, sig));
                        }
                    }
                }
                g.names.insert(crate::hier::name_key(&name), rs);
            }
        }
        {
            for (k, l) in parts("callable_paths") {
                let Item::Proc(q) = k else { continue };
                if let Some(sig) = sig_of(&l) {
                    g.paths.insert(q, sig);
                }
            }
        }
        if let Some(sd) = find("slot_dispatchers") {
            let mut last: Option<u32> = None;
            for insn in &image.procs[sd as usize].code {
                if let (PUSH_VAL, Some(Operand::Value(v))) = (insn.opcode, insn.operands.first()) {
                    match v.constant {
                        Const::Proc(q) => last = Some(q.0),
                        Const::Str(s) => {
                            let text = String::from_utf8_lossy(image.string(s)).into_owned();
                            let mut it = text.split(':').map(|x| x.parse::<usize>());
                            let (i, r) = (it.next(), it.next());
                            let field = text.split(':').nth(2);
                            let listed: Option<usize> = field.and_then(|l| l.strip_prefix('@')).and_then(|x| x.parse::<usize>().ok()).map(|x| x.saturating_sub(1));
                            let passed: Option<Vec<usize>> = match field {
                                Some("*") | None => None,
                                Some(l) if l.starts_with('@') => None,
                                Some(l) => Some(l.split(',').filter_map(|x| x.parse::<usize>().ok()).map(|x| x.saturating_sub(1)).collect()),
                            };
                            if let (Some(q), Some(Ok(i)), Some(Ok(r))) = (last.take(), i, r) {
                                g.slot_sites.insert(q, (i.saturating_sub(1), r.checked_sub(1), passed, listed));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(pd) = find("planned_dispatchers") {
            for insn in &image.procs[pd as usize].code {
                if let (PUSH_VAL, Some(Operand::Value(v))) = (insn.opcode, insn.operands.first()) {
                    if let Const::Proc(q) = v.constant {
                        g.planned.insert(q.0);
                    }
                }
            }
        }
        g
    }

    pub fn active(&self) -> bool {
        !self.home.is_empty()
    }
}
