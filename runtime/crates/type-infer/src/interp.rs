//! One proc's abstract interpretation: the value stack, the Cache and CacheKey registers, the locals, arguments and `.`
//! are followed per instruction (a local narrowed by `istype()`, `isnull()`, a truth test or `?.` keeps the narrowed set on
//! that branch); fields, globals, returns and parameters are the model's locations. Every write joins into its location.
//! Semantics follow the interpreter (`bvm` `vm.rs` `step`, `vars.rs`, `calls.rs`, `arith.rs`): each rule cites what it reads.

use std::collections::{HashMap, VecDeque};

use rustydream_bvm::ops::{self, Count};
use rustydream_image::{Operand, ProcOwner, VarRef};

use crate::lattice::*;
use crate::model::{Cat, EscKind, ListEsc, Model, NOPROV};

pub const ARG: u32 = 0x4000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Narrow {
    Truthy,
    Null,
    Type(u32),
    /// A test of the value's kind (`islist()`, `ispath()`, `isnum()`, `istext()`): the kind bits it admits.
    Kind(u16),
    /// A test that holds only for some values of a kind (two-argument `ispath(x, T)`): it narrows to the kind
    /// when it holds and says nothing when it fails (`x` may be a path outside `T`).
    KindSome(u16),
    /// `x == "t"` (a `StrId`): holds only for that text; when it fails and the text is `"vars"`, `x` is any text but `"vars"`
    /// (`lattice::NOT_VARS`), what bounds a computed `vars[x]` read after the generated readers' guard.
    Text(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact {
    None,
    /// The value read from a local or argument slot.
    Var(u32),
    /// A test of a slot: (slot, test, the value is true when the test holds).
    Is(u32, Narrow, bool),
    /// A whole-number constant (`PushInt`, a number `PushVal`): a named-argument package's position keys.
    Int(u32),
}

/// What a named-argument package entry binds to: a position (1-based, DM's key for a positional argument), a parameter name (a
/// literal text key), or nothing the analysis knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PackKey {
    Pos(u32),
    Name(u32),
    Unknown,
}

#[derive(Clone, Copy, Debug)]
pub struct SV {
    pub v: AVal,
    pub prov: u32,
    pub fact: Fact,
}

impl SV {
    fn of(v: AVal, prov: u32) -> SV {
        SV { v, prov, fact: Fact::None }
    }
}

#[derive(Clone)]
pub struct St {
    pub stack: Vec<SV>,
    pub cache: AVal,
    pub key: AVal,
    pub cache_saved: Vec<AVal>,
    pub key_saved: Vec<AVal>,
    pub locals: Vec<AVal>,
    pub args: Vec<AVal>,
    pub dot: AVal,
    pub flag: Fact,
    pub iter: AVal,
    pub iter_saved: Vec<AVal>,
    /// The assoc values of the list being iterated (`for (var/k, v in L)`).
    pub iterv: AVal,
    pub iterv_saved: Vec<AVal>,
    pub eval: AVal,
}

/// What the recording pass reports per instruction (`report.rs` reads them).
#[derive(Clone, Debug)]
pub enum Event {
    /// A field read (`GetVar` of a chain ending in a field, `o.x` in any operand): the receiver, the locations, the value.
    FieldRead { recv: AVal, locs: Vec<u32>, value: AVal },
    FieldWrite { recv: AVal, locs: Vec<u32>, value: AVal },
    /// A global read or write.
    Global { loc: u32, write: bool, value: AVal },
    /// An arithmetic or comparison operand pair.
    Arith { op: u32, a: AVal, b: AVal },
    /// A local, argument or `.` read or write (by the flow state).
    Slot { write: bool, value: AVal },
    /// A call: its possible targets, whether it is dynamic, whether a host proc can also run, whether it went through a
    /// wide group, whether the receiver's class is known (an object of one class other than "any", or null).
    /// `recv`: that class (`ANY` when not known).
    Call { targets: Vec<u32>, dynamic: bool, host: bool, wide: bool, recv_known: bool, recv: u32 },
}

pub struct Interp {
    result_kind: Vec<Option<u16>>,
    pub events: Vec<(u32, u32, Event)>,
    recording: bool,
    reads: Vec<u32>,
    own_grew: bool,
    /// Work of the last `run` (`TYPE_INFER_TRACE`): blocks interpreted, call targets entered.
    pub stat_blocks: u64,
    pub stat_targets: u64,
    /// `TYPE_INFER_OPTIME=<proc path>`: time spent per opcode while analysing that proc.
    optime: Option<(String, HashMap<u32, (f64, u64)>)>,
    timed: bool,
    /// The instruction being interpreted (for escape sites).
    at: (u32, u32),
    /// The store being interpreted names `vars` in its own variable chain (`D.vars[k] = v`): its by-name write is an
    /// explicit one, not a store into an untracked list.
    vars_chain: bool,
    /// The operator procs (`operator+`, `operator+=`, ...) an object of a class can run, by class.
    operators: HashMap<u32, std::rc::Rc<[u32]>>,
    /// Targets of `call()` by proc value, path or name, by (opcode, called value, receiver): (targets, dynamic, host).
    dyn_targets: HashMap<(u32, AVal, AVal), (std::rc::Rc<[u32]>, bool, bool)>,
    /// Set while `slot_site_call` calls the slot dispatcher itself (for its return), so that call is not modelled at its site again.
    in_slot_site: bool,
    /// The named-argument package the last instruction built, (proc, pc, entries): the arglist call that follows binds each entry
    /// to its own parameter (`f(a, b = x)`: `a` to the first, `x` to `b`) instead of every entry to every parameter.
    last_pack: Option<(u32, usize, Vec<(PackKey, SV)>)>,
}

/// Result kinds of the built-in operations with no rule of their own (a missing row means "anything").
fn result_bits(name: &str) -> Option<u16> {
    let num = NUM;
    let txt = STR;
    Some(match name {
        "Not" | "Tne" | "Tl" | "Tg" | "Tle" | "Tge" | "IsNum" | "IsText" | "IsPath" | "IsSubPath" | "IsList" | "IsFile"
        | "IsIcon" | "GetFlag" | "Length" | "LengthChar" | "FindText" | "FindTextEx" | "FindTextChar" | "FindLastText" | "Prob"
        | "Rand" | "RandRange" | "Roll" | "Round" | "RoundN" | "Ceil" | "Abs" | "Sqrt" | "Sin" | "Cos" | "Tan" | "ArcSin"
        | "ArcCos" | "ArcTan" | "ArcTan2" | "LogE" | "Log" | "GetDist" | "RefCount" | "HasCall" | "TestEquiv" | "TestNotEquiv"
        | "Bnot" | "Square" | "IsNan" | "IsInf" | "FExists" | "SortText" | "SortTextEx" | "Text2Ascii" => num,
        "Format" | "AddText" | "Num2Text" | "Num2TextSigFigs" | "Num2TextRadix" | "Ref" => txt,
        "Text2Num" | "Text2NumRadix" => num | NULL,
        "UpperText" | "LowerText" | "CopyText" | "CopyTextChar" | "ReplaceText" | "ReplaceTextEx" | "ReplaceTextChar"
        | "HtmlEncode" | "HtmlDecode" | "UrlEncode" | "UrlDecode" | "Md5" | "Sha1" | "CKey" | "CKeyEx" | "Time2Text"
        | "Time2TextTZ" | "JsonEncode" | "JsonEncodeFlags" | "List2Params" | "Rgb" | "Rgba" | "RgbEx" | "Ascii2Text" | "TrimText"
        | "JoinText" | "SpliceTextChar" | "File2Text" => txt | NULL,
        "NewList" | "NewAssocList" | "NewAList" | "EmptyList" | "TypesOf" | "View" | "OView" | "Range" | "ORange" | "Block"
        | "BlockCoordinates" | "Viewers" | "OViewers" | "Hearers" | "OHearers" | "SplitText" | "SplitTextChar" | "IconStates"
        | "FList" => LIST,
        _ => return None,
    })
}

/// Built-in operations that read an operand and keep nothing of it (a bound `vars` list passed to one does not escape).
/// Whether a built-in operation with no rule of its own can keep a reference to an argument: only a native call
/// (`call_ext`) and a call. Every other host operation reads its arguments (a list argument's contents are copied, as
/// `list + L`, `L.Add(L2)`, `matrix(L)` and the database's bound values do) and keeps no reference to them.
fn may_retain(row: &ops::OpInfo) -> bool {
    matches!(row.name, "CallExt" | "CallExtArgList") || matches!(row.flow, ops::Flow::Call)
}

/// Whether a variable chain reads a `vars` variable (`x.vars`, `vars`).
fn names_vars(m: &Model, var: &VarRef) -> bool {
    match var {
        VarRef::Field(n) => m.image.string(*n) == b"vars",
        VarRef::SetCache(a, b) => names_vars(m, a) || names_vars(m, b),
        _ => false,
    }
}

fn word(insn: &rustydream_image::Insn, i: usize) -> u32 {
    match insn.operands.get(i) {
        Some(Operand::Word(w)) => *w,
        Some(Operand::Target(t)) => *t,
        _ => 0,
    }
}

fn targets_of(insn: &rustydream_image::Insn, out: &mut Vec<usize>) {
    for o in &insn.operands {
        match o {
            Operand::Target(t) => out.push(*t as usize),
            Operand::Switch { cases, default } => {
                out.extend(cases.iter().map(|c| c.1 as usize));
                out.push(*default as usize);
            }
            Operand::PickSwitch { cases, default } => {
                out.extend(cases.iter().map(|c| c.1 as usize));
                out.push(*default as usize);
            }
            Operand::RangeSwitch { ranges, exact, default } => {
                out.extend(ranges.iter().map(|c| c.2 as usize));
                out.extend(exact.iter().map(|c| c.1 as usize));
                out.push(*default as usize);
            }
            Operand::PickProb(ts) => out.extend(ts.iter().map(|t| *t as usize)),
            _ => {}
        }
    }
}

/// Opcodes whose `Word` operand 0 is a branch target the decoder kept as a word.
fn jump_word(op: u32) -> bool {
    matches!(op, 0xf | 0x10 | 0x11 | 0xf8 | 0xf9 | 0xfa | 0xb2 | 0xb3 | 0x25 | 0x12c | 0x12e | 0x12f | 0x13d | 0x13e | 0xfd | 0xff)
}

impl Interp {
    pub fn new() -> Interp {
        let mut result_kind = vec![None; 0x200];
        for (op, slot) in result_kind.iter_mut().enumerate() {
            if let Some(r) = ops::lookup(op as u32) {
                *slot = result_bits(r.name);
            }
        }
        Interp { result_kind, events: Vec::new(), recording: false, reads: Vec::new(), own_grew: false, stat_blocks: 0, stat_targets: 0, optime: std::env::var("TYPE_INFER_OPTIME").ok().map(|s| (s, HashMap::new())), timed: false, at: (0, 0), dyn_targets: HashMap::new(), last_pack: None, operators: HashMap::new(), vars_chain: false, in_slot_site: false }
    }

    /// Analyse proc `p` to its own fixpoint; with `record`, then run every reachable block once more recording events.
    /// Returns the locations it read.
    pub fn run(&mut self, m: &mut Model, p: u32, queue: &mut VecDeque<u32>, record: Option<()>) -> Vec<u32> {
        let r = self.run_inner(m, p, queue, record);
        m.flush_cells(queue);
        r
    }

    fn run_inner(&mut self, m: &mut Model, p: u32, queue: &mut VecDeque<u32>, record: Option<()>) -> Vec<u32> {
        self.reads.clear();
        self.stat_blocks = 0;
        self.stat_targets = 0;
        self.timed = self.optime.as_ref().is_some_and(|(want, _)| crate::hier::proc_label(m.image, rustydream_image::ProcId(p)) == *want);
        let code = &m.image.procs[p as usize].code;
        if code.is_empty() {
            return Vec::new();
        }
        let n = code.len();
        let mut leader = vec![false; n + 1];
        leader[0] = true;
        let mut tg = Vec::new();
        for (i, insn) in code.iter().enumerate() {
            tg.clear();
            targets_of(insn, &mut tg);
            let row = ops::lookup(insn.opcode);
            let flow = row.map(|r| r.flow).unwrap_or(ops::Flow::Fall);
            if jump_word(insn.opcode) {
                if let Some(Operand::Word(w)) = insn.operands.first() {
                    tg.push(*w as usize);
                }
            }
            for &t in &tg {
                if t <= n {
                    leader[t] = true;
                }
            }
            if flow != ops::Flow::Fall || !tg.is_empty() {
                leader[i + 1] = true;
            }
        }
        let has_try = code.iter().any(|i| i.opcode == 0x12c);
        let mut rounds = 0;
        let mut states: Vec<Option<Box<St>>>;
        loop {
            rounds += 1;
            self.own_grew = false;
            states = vec![None; n + 1];
            states[0] = Some(Box::new(self.entry(m, p)));
            let mut work: VecDeque<usize> = VecDeque::new();
            let mut inq = vec![false; n + 1];
            work.push_back(0);
            inq[0] = true;
            while let Some(pc) = work.pop_front() {
                inq[pc] = false;
                let Some(st) = states[pc].as_deref().cloned() else { continue };
                let mut out: Vec<(usize, St)> = Vec::new();
                self.stat_blocks += 1;
                self.block(m, p, pc, st, &leader, queue, &mut out);
                for (to, s) in out {
                    if to > n {
                        continue;
                    }
                    let grew = match &mut states[to] {
                        Some(old) => join_state(m, old, s),
                        slot @ None => {
                            *slot = Some(Box::new(s));
                            true
                        }
                    };
                    if grew && !inq[to] {
                        inq[to] = true;
                        work.push_back(to);
                    }
                }
            }
            if let Some((_, times)) = self.optime.as_mut() {
                if self.timed {
                    let mut v: Vec<_> = times.iter().map(|(k, v)| (*k, *v)).collect();
                    v.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
                    let names: Vec<String> = v.iter().take(8).map(|(k, (t, n))| format!("{}={t:.2}s/{n}", ops::lookup(*k).map_or("?", |r| r.name))).collect();
                    eprintln!("type-infer: optime round {rounds} has_try {has_try} grew {}: {}", self.own_grew, names.join(" "));
                    times.clear();
                }
            }
            if !(has_try && self.own_grew) || rounds > 20 {
                break;
            }
        }
        if record.is_some() {
            self.recording = true;
            for pc in 0..n {
                if leader[pc] {
                    if let Some(st) = states[pc].as_deref().cloned() {
                        let mut out = Vec::new();
                        self.block(m, p, pc, st, &leader, queue, &mut out);
                    }
                }
            }
            self.recording = false;
        }
        std::mem::take(&mut self.reads)
    }

    fn entry(&mut self, m: &mut Model, p: u32) -> St {
        let d = &m.image.procs[p as usize];
        let src = self.read_loc(m, m.src_loc(p));
        let mut args = Vec::with_capacity(d.params.len());
        for i in 0..d.params.len() as u32 {
            let l = m.arg_loc(p, i).unwrap();
            args.push(self.read_loc(m, l));
        }
        let locals = d.locals.iter().map(|l| crate::model::const_kind(&l.default)).collect();
        St {
            stack: Vec::new(),
            cache: src,
            key: AVal::NULLV,
            cache_saved: Vec::new(),
            key_saved: Vec::new(),
            locals,
            args,
            dot: AVal::NULLV,
            flag: Fact::None,
            iter: AVal::BOT,
            iter_saved: Vec::new(),
            iterv: AVal::BOT,
            iterv_saved: Vec::new(),
            eval: AVal::NULLV,
        }
    }

    fn read_loc(&mut self, m: &Model, l: u32) -> AVal {
        self.reads.push(l);
        m.vals[l as usize]
    }

    fn write_loc(&mut self, m: &mut Model, l: u32, v: AVal, prov: u32, spread: bool, queue: &mut VecDeque<u32>) {
        if m.write(l, v, prov, spread, queue) {
            self.own_grew = true;
        }
    }

    fn ev(&mut self, p: u32, pc: usize, e: Event) {
        if self.recording {
            self.events.push((p, pc as u32, e));
        }
    }

    /// Run the block at `pc` to its end; successors with their states go to `out`.
    #[allow(clippy::too_many_arguments)]
    fn block(&mut self, m: &mut Model, p: u32, start: usize, mut st: St, leader: &[bool], queue: &mut VecDeque<u32>, out: &mut Vec<(usize, St)>) {
        let code = &m.image.procs[p as usize].code;
        let n = code.len();
        let mut pc = start;
        loop {
            if pc >= n {
                return;
            }
            let insn = &code[pc];
            let timed = self.timed;
            self.at = (p, pc as u32);
            m.at = self.at;
            let t0 = std::time::Instant::now();
            let fall = self.step(m, p, pc, insn, &mut st, queue, out);
            if timed {
                let e = self.optime.as_mut().unwrap().1.entry(insn.opcode).or_default();
                e.0 += t0.elapsed().as_secs_f64();
                e.1 += 1;
            }
            if !fall {
                return;
            }
            pc += 1;
            if pc <= n && leader[pc] {
                out.push((pc, st));
                return;
            }
        }
    }

    fn pop(&mut self, st: &mut St, m: &mut Model) -> SV {
        match st.stack.pop() {
            Some(v) => v,
            None => {
                m.stack_mismatch += 1;
                SV::of(m.opaque(), NOPROV)
            }
        }
    }

    fn popn(&mut self, st: &mut St, m: &mut Model, k: usize) -> Vec<SV> {
        if st.stack.len() < k {
            m.stack_mismatch += 1;
            let mut v: Vec<SV> = std::mem::take(&mut st.stack);
            while v.len() < k {
                v.insert(0, SV::of(m.opaque(), NOPROV));
            }
            return v;
        }
        let at = st.stack.len() - k;
        st.stack.split_off(at)
    }

    fn push(&self, st: &mut St, v: SV) {
        st.stack.push(v);
    }

    fn root_sv(&self, m: &mut Model, cat: Cat, p: u32, pc: usize, v: AVal) -> SV {
        let r = m.root(cat, p, pc as u32);
        SV::of(v, r)
    }

    /// A value handed to code the analysis does not follow (a list element store, a host proc's argument): a bound `vars`
    /// list there may come back from any opaque read.
    fn escape(&mut self, m: &mut Model, v: AVal, why: ListEsc, queue: &mut VecDeque<u32>) {
        m.at = self.at;
        m.escape_value(v, why, queue);
    }

    /// A value passed to a host proc: a bound `vars` list escapes; a list does not (a host proc copies what it reads
    /// from a list and keeps no reference to one; its result can be any list passed to it, `Interp::call`).
    fn escape_vars_only(&mut self, m: &mut Model, v: AVal, queue: &mut VecDeque<u32>) {
        m.at = self.at;
        m.escape_value(v.without(LIST), ListEsc::UnfollowedCall, queue);
    }

    // ---- list elements (section 2a)

    /// The items (and with `values`, the assoc values) of every cell a list value can be; an untracked one is unknown.
    fn elems(&mut self, m: &mut Model, p: u32, pc: usize, list: AVal, items: bool, values: bool) -> SV {
        let mut v = AVal::BOT;
        let mut prov = NOPROV;
        for c in m.members(list) {
            if c == TOP_CELL {
                v = m.hier.join(v, m.opaque());
                prov = m.root(Cat::ListElement, p, pc as u32);
                continue;
            }
            let (il, vl) = m.cell_locs(c);
            if items {
                let x = self.read_loc(m, il);
                v = m.hier.join(v, x);
                if prov == NOPROV && !x.is_bot() {
                    prov = il;
                }
            }
            if values {
                let x = self.read_loc(m, vl);
                v = m.hier.join(v, x);
                if prov == NOPROV && !x.is_bot() {
                    prov = vl;
                }
            }
        }
        SV::of(v, prov)
    }

    /// Store `v` as an item (`values`: as an assoc value) of every cell a list value can be.
    fn store_elem(&mut self, m: &mut Model, list: AVal, v: SV, values: bool, queue: &mut VecDeque<u32>) {
        if v.v.is_bot() {
            return;
        }
        for c in m.members(list) {
            if c == TOP_CELL {
                self.escape(m, v.v, ListEsc::IntoUntrackedList, queue);
                continue;
            }
            let (il, vl) = m.cell_locs(c);
            self.write_loc(m, if values { vl } else { il }, v.v, v.prov, false, queue);
        }
    }

    /// `dst += src` as `list.Add` does it: a list's items and assoc values, anything else as one item.
    fn add_into(&mut self, m: &mut Model, p: u32, pc: usize, dst: AVal, src: SV, queue: &mut VecDeque<u32>) {
        if src.v.has(LIST) {
            let items = self.elems(m, p, pc, src.v, true, false);
            let vals = self.elems(m, p, pc, src.v, false, true);
            self.store_elem(m, dst, items, false, queue);
            self.store_elem(m, dst, vals, true, queue);
        }
        if src.v.has(VARS | GVARS) {
            // A bound `vars` list adds its variable names.
            self.store_elem(m, dst, SV::of(AVal::STRV, NOPROV), false, queue);
        }
        let rest = src.v.without(LIST | VARS | GVARS);
        if !rest.is_bot() {
            self.store_elem(m, dst, SV { v: rest, ..src }, false, queue);
        }
    }

    /// The value every parameter takes from `arglist(L)`.
    fn arglist_value(&mut self, m: &mut Model, p: u32, pc: usize, l: AVal) -> SV {
        let ms = m.members(l);
        let pack = !ms.is_empty() && ms.iter().all(|&c| c != TOP_CELL && m.hier.cells.borrow_mut().flags_of(c) & CELL_PACK != 0);
        let mut sv = self.elems(m, p, pc, l, !pack, true);
        if ms.contains(&TOP_CELL) || l.bits & !(LIST | NULL) != 0 {
            sv.v = m.hier.join(sv.v, m.opaque());
            sv.prov = m.root(Cat::ArglistParam, p, pc as u32);
        }
        // A parameter not named or passed is null.
        sv.v = m.hier.join(sv.v, AVal::NULLV);
        sv
    }

    /// A new list made at this instruction (tag: which one, when an instruction makes more than one).
    fn new_list(&mut self, m: &mut Model, p: u32, pc: usize, tag: u32, flags: u8) -> AVal {
        let set = m.alloc_set(p, pc as u32, tag, flags);
        AVal::list(set)
    }

    fn drop_facts(st: &mut St, slot: u32) {
        let hit = |f: &Fact| matches!(f, Fact::Var(s) | Fact::Is(s, _, _) if *s == slot);
        for v in st.stack.iter_mut() {
            if hit(&v.fact) {
                v.fact = Fact::None;
            }
        }
        if hit(&st.flag) {
            st.flag = Fact::None;
        }
    }

    fn narrow(m: &Model, v: AVal, n: Narrow, pos: bool) -> AVal {
        match (n, pos) {
            (Narrow::Truthy, true) => v.without(NULL),
            (Narrow::Truthy, false) => AVal { bits: v.bits & (NULL | NUM | STR), ..v }.norm(),
            (Narrow::Null, true) => AVal { bits: v.bits & NULL, ..v }.norm(),
            (Narrow::Null, false) => v.without(NULL),
            (Narrow::Kind(k), true) => AVal { bits: v.bits & k, ..v }.norm(),
            (Narrow::Kind(k), false) => v.without(k),
            (Narrow::KindSome(k), true) => AVal { bits: v.bits & k, ..v }.norm(),
            (Narrow::KindSome(_), false) => v,
            (Narrow::Text(t), true) => {
                let mut r = AVal { bits: v.bits & STR, ..v }.norm();
                if r.has(STR) {
                    r.s = t;
                }
                r
            }
            (Narrow::Text(t), false) => {
                if !v.has(STR) {
                    v
                } else if v.s == t {
                    v.without(STR)
                } else if (v.s == ANY || v.s == LIT) && m.name_texts.get(b"vars".as_slice()) == Some(&t) {
                    AVal { s: crate::lattice::NOT_VARS, ..v }
                } else {
                    v
                }
            }
            (Narrow::Type(t), true) => {
                if t & PRIM != 0 {
                    if t & 0xff == 40 { AVal { bits: v.bits & (LIST | VARS | GVARS), ..v }.norm() } else { v }
                } else if m.plain_class(t) {
                    // A class of the program (or `/atom` and below): only one of its objects passes `istype()`.
                    let mut r = AVal { bits: v.bits & OBJ, ..v }.norm();
                    if r.has(OBJ) {
                        r.obj = m.hier.meet(r.obj, t);
                    }
                    r
                } else {
                    let mut r = AVal { bits: v.bits & (OBJ | TYPE | INST | RES | LIST), ..v }.norm();
                    if r.has(OBJ) {
                        r.obj = m.hier.meet(r.obj, t);
                    }
                    r
                }
            }
            (Narrow::Type(t), false) => {
                if t & PRIM == 0 && v.has(OBJ) && v.obj != ANY && m.hier.is_sub(v.obj, t) { v.without(OBJ) } else { v }
            }
        }
    }

    fn apply(m: &Model, st: &mut St, f: Fact, flag_true: bool) {
        let (slot, n, pos) = match f {
            Fact::Is(s, n, pos) => (s, n, pos),
            Fact::Var(s) => (s, Narrow::Truthy, true),
            Fact::None | Fact::Int(_) => return,
        };
        let holds = pos == flag_true;
        let cell = if slot & ARG != 0 { st.args.get_mut((slot & !ARG) as usize) } else { st.locals.get_mut(slot as usize) };
        if let Some(c) = cell {
            *c = Self::narrow(m, *c, n, holds);
        }
    }

    // ---- variables

    fn read_var(&mut self, m: &mut Model, p: u32, pc: usize, var: &VarRef, st: &mut St, queue: &mut VecDeque<u32>) -> SV {
        match var {
            VarRef::Local(i) => {
                let v = st.locals.get(*i as usize).copied().unwrap_or(AVal::NULLV);
                self.ev(p, pc, Event::Slot { write: false, value: v });
                let prov = m.local_loc(p, *i).unwrap_or(NOPROV);
                SV { v, prov, fact: Fact::Var(*i) }
            }
            VarRef::Arg(i) => {
                let v = st.args.get(*i as usize).copied().unwrap_or(AVal::NULLV);
                self.ev(p, pc, Event::Slot { write: false, value: v });
                let prov = m.arg_loc(p, *i).unwrap_or(NOPROV);
                SV { v, prov, fact: Fact::Var(ARG | *i) }
            }
            VarRef::Global(g) => {
                let l = m.global_loc[g.index()];
                let v = self.read_loc(m, l);
                self.ev(p, pc, Event::Global { loc: l, write: false, value: v });
                SV::of(v, l)
            }
            VarRef::Dot => SV::of(st.dot, m.dot_loc(p)),
            VarRef::Src => {
                let l = m.src_loc(p);
                SV::of(self.read_loc(m, l), l)
            }
            VarRef::Usr => SV::of(self.read_loc(m, m.usr_loc), m.usr_loc),
            VarRef::World => SV::of(AVal::obj(m.world_cls), NOPROV),
            VarRef::Null => SV::of(AVal::NULLV, NOPROV),
            VarRef::Args => {
                let set = m.args_set(p, queue);
                if set == TOP_SET { self.root_sv(m, Cat::Frame, p, pc, AVal::LISTV) } else { SV::of(AVal::list(set), NOPROV) }
            }
            VarRef::Cache => SV::of(st.cache, NOPROV),
            VarRef::CacheKey => SV::of(st.key, NOPROV),
            VarRef::CacheIndex => {
                let (c, k) = (st.cache, st.key);
                self.index_read(m, p, pc, c, k, queue)
            }
            VarRef::Field(name) => {
                let c = st.cache;
                self.field_read(m, p, pc, c, name.0)
            }
            VarRef::SetCache(a, b) => {
                let v = self.read_var(m, p, pc, a, st, queue);
                st.cache = v.v;
                self.read_var(m, p, pc, b, st, queue)
            }
            VarRef::Initial(inner) | VarRef::IsSaved(inner) => {
                self.eval_cache_chain(m, p, pc, inner, st, queue);
                if matches!(var, VarRef::IsSaved(_)) {
                    SV::of(AVal::NUMV, NOPROV)
                } else {
                    let o = m.opaque();
                    self.root_sv(m, Cat::Frame, p, pc, o)
                }
            }
            VarRef::Callee | VarRef::Caller => SV::of(AVal::obj(m.cls_of("/callee")).with(NULL), NOPROV),
            VarRef::DynamicProc(_) | VarRef::DynamicVerb(_) | VarRef::StaticProc(_) | VarRef::StaticVerb(_) => {
                SV::of(AVal::BOT, NOPROV)
            }
        }
    }

    /// The Cache-register effects of a chain read only for its side effect (`initial()`, `issaved()`).
    fn eval_cache_chain(&mut self, m: &mut Model, p: u32, pc: usize, var: &VarRef, st: &mut St, queue: &mut VecDeque<u32>) {
        if let VarRef::SetCache(a, b) = var {
            let v = self.read_var(m, p, pc, a, st, queue);
            st.cache = v.v;
            self.eval_cache_chain(m, p, pc, b, st, queue);
        }
    }

    fn write_var(&mut self, m: &mut Model, p: u32, pc: usize, var: &VarRef, v: SV, st: &mut St, queue: &mut VecDeque<u32>) {
        match var {
            VarRef::Local(i) => {
                let i = *i as usize;
                if i >= st.locals.len() {
                    st.locals.resize(i + 1, AVal::NULLV);
                }
                // A proven local (`Model::caps`) holds only its kind, in the block's state as in its whole-proc location.
                let v = match m.local_loc(p, i as u32) {
                    Some(l) => SV { v: m.capped(l, v.v), ..v },
                    None => v,
                };
                st.locals[i] = v.v;
                Self::drop_facts(st, i as u32);
                self.ev(p, pc, Event::Slot { write: true, value: v.v });
                if let Some(l) = m.local_loc(p, i as u32) {
                    self.write_loc(m, l, v.v, v.prov, false, queue);
                }
            }
            VarRef::Arg(i) => {
                let i = *i as usize;
                if i >= st.args.len() {
                    st.args.resize(i + 1, AVal::NULLV);
                }
                st.args[i] = v.v;
                Self::drop_facts(st, ARG | i as u32);
                self.ev(p, pc, Event::Slot { write: true, value: v.v });
                if let Some(l) = m.arg_loc(p, i as u32) {
                    self.write_loc(m, l, v.v, v.prov, false, queue);
                }
            }
            VarRef::Global(g) => {
                let l = m.global_loc[g.index()];
                self.ev(p, pc, Event::Global { loc: l, write: true, value: v.v });
                self.write_loc(m, l, v.v, v.prov, false, queue);
            }
            VarRef::Dot => {
                st.dot = v.v;
                let l = m.dot_loc(p);
                self.write_loc(m, l, v.v, v.prov, false, queue);
            }
            VarRef::Src => {
                let l = m.src_loc(p);
                self.write_loc(m, l, v.v, v.prov, false, queue);
            }
            VarRef::Usr => {
                let l = m.usr_loc;
                self.write_loc(m, l, v.v, v.prov, false, queue);
            }
            VarRef::Null => {}
            VarRef::Cache => st.cache = v.v,
            VarRef::CacheKey => st.key = v.v,
            VarRef::CacheIndex => {
                let (c, k) = (st.cache, st.key);
                self.index_write(m, p, pc, c, SV::of(k, NOPROV), v, queue);
            }
            VarRef::Field(name) => {
                let c = st.cache;
                self.field_write(m, p, pc, c, name.0, v, queue);
            }
            VarRef::SetCache(a, b) => {
                let r = self.read_var(m, p, pc, a, st, queue);
                st.cache = r.v;
                let outer = self.vars_chain;
                self.vars_chain |= names_vars(m, a);
                self.write_var(m, p, pc, b, v, st, queue);
                self.vars_chain = outer;
            }
            _ => {}
        }
    }

    fn field_read(&mut self, m: &mut Model, p: u32, pc: usize, recv: AVal, name: u32) -> SV {
        let text = m.image.string(rustydream_image::StrId(name));
        let mut v = AVal::BOT;
        let mut prov = NOPROV;
        let mut locs_out: Vec<u32> = Vec::new();
        if recv.has(OBJ) {
            match text {
                b"vars" => v = m.hier.join(v, AVal::vars(recv.obj)),
                b"type" => v = m.hier.join(v, AVal::ty(recv.obj)),
                b"parent_type" => v = m.hier.join(v, AVal::ty(ANY).with(NULL)),
                _ => {
                    let locs = m.field_locs(recv.obj, name);
                    for &l in locs.iter() {
                        let x = self.read_loc(m, l);
                        v = m.hier.join(v, x);
                        if prov == NOPROV || !x.is_bot() {
                            prov = l;
                        }
                    }
                    locs_out.extend(locs.iter().copied());
                    if locs.is_empty() {
                        // No declaration and no builtin of the name: a runtime error on every object (no value).
                    }
                }
            }
            // A deleted object reads as null (`Vm::live`).
            if v.has(OBJ) {
                v = v.with(NULL);
            }
        }
        if recv.has(LIST | VARS | GVARS) {
            match text {
                b"len" => v = m.hier.join(v, AVal::NUMV),
                b"type" => v = m.hier.join(v, AVal::ty(PRIM | 40)),
                _ => {}
            }
        }
        if recv.has(TYPE) {
            // `T.x` of a type path reads the prototype's constant.
            let c = recv.ty;
            let locs = if c & PRIM == 0 { m.field_locs(c, name) } else { std::rc::Rc::from(Vec::new()) };
            let mut builtin = false;
            for &l in locs.iter() {
                if let crate::model::Loc::Field(f) = m.locs[l as usize] {
                    for (_, k) in &m.fields.fields[f as usize].defaults {
                        v = m.hier.join(v, crate::model::const_kind(k));
                    }
                } else {
                    builtin = true;
                }
            }
            v = v.with(NULL).with(HIDDEN);
            if builtin || c == ANY {
                v = m.hier.join(v, m.opaque());
            }
        }
        if recv.has(RES | INST | HIDDEN | STR) {
            let o = m.opaque();
            v = m.hier.join(v, o);
            prov = m.root(Cat::HostResult, p, pc as u32);
        }
        self.ev(p, pc, Event::FieldRead { recv, locs: locs_out, value: v });
        SV::of(v, prov)
    }

    fn field_write(&mut self, m: &mut Model, p: u32, pc: usize, recv: AVal, name: u32, v: SV, queue: &mut VecDeque<u32>) {
        let mut locs_out = Vec::new();
        if recv.has(OBJ) {
            let locs = m.field_locs(recv.obj, name);
            let spread = recv.obj == ANY;
            if spread {
                m.note_escape(EscKind::UnknownReceiverWrite, p, pc as u32, ANY, v.v);
            }
            // A write by a constant name to a receiver of unknown class reaches every field of that name, in both modes:
            // it is not a by-name write (those are bounded by their name), just a receiver the analysis lost.
            for &l in locs.iter() {
                self.write_loc(m, l, v.v, v.prov, spread, queue);
            }
            locs_out.extend(locs.iter().copied());
            if matches!(m.image.string(rustydream_image::StrId(name)), b"vars") {
                // `D.vars = x` is an error.
            }
        }
        if recv.has(LIST) && m.image.string(rustydream_image::StrId(name)) == b"len" {
            // `L.len = n` pads with nulls.
            self.store_elem(m, recv, SV::of(AVal::NULLV, NOPROV), false, queue);
        }
        self.ev(p, pc, Event::FieldWrite { recv, locs: locs_out, value: v.v });
    }

    /// A key that cannot be the text "vars": no text at all, a text proven not to be "vars" (`lattice::NOT_VARS`, the generated
    /// readers' guard) or one known text other than "vars". Its other kinds cannot reach the list either: a number indexes a name
    /// (a text, joined by the caller), null and anything else read null.
    fn not_vars(m: &Model, key: AVal) -> bool {
        if !key.has(STR) || key.s == crate::lattice::NOT_VARS {
            return true;
        }
        key.one_text().is_some_and(|t| m.name_texts.get(b"vars".as_slice()) != Some(&t))
    }

    fn index_read(&mut self, m: &mut Model, p: u32, pc: usize, list: AVal, key: AVal, queue: &mut VecDeque<u32>) -> SV {
        let mut v = AVal::BOT;
        let mut prov = NOPROV;
        if list.has(VARS) {
            if key.one_text().is_some() && key.bits & !(STR) == 0 {
                let r = self.field_read(m, p, pc, AVal::obj(list.vars), key.s);
                v = m.hier.join(v, r.v);
                prov = r.prov;
            } else {
                // A name the code computes: any variable the site can reach (`Model::by_name_locs`), read through one aggregate
                // location; or the object's own `vars` list (its `vars` variable; found by the store check in
                // `init_special_list_names`).
                let literal = key.has(STR) && key.s == LIT && key.bits & !(STR | NULL) == 0;
                let locs = m.by_name_locs(list.vars, literal);
                let a = m.agg(&locs, queue);
                let x = self.read_loc(m, a);
                v = m.hier.join(v, x);
                v = m.hier.join(v, AVal::NULLV);
                prov = a;
                // Unless the name is proven not to be "vars" (the generated readers' guard): `D.vars["vars"]` is the list itself.
                if !Self::not_vars(m, key) {
                    v = m.hier.join(v, AVal::vars(list.vars));
                } else if key.has(NUM) {
                    v = m.hier.join(v, AVal::STRV);
                }
            }
        }
        if list.has(GVARS) {
            if key.one_text().is_some() && key.bits & !STR == 0 {
                if let Some(&g) = m.global_by_name.get(&key.s) {
                    let l = m.global_loc[g as usize];
                    v = m.hier.join(v, self.read_loc(m, l));
                    prov = l;
                }
            } else {
                if Self::not_vars(m, key) {
                    // A name proven not to be "vars" (the generated `global_var_by_name()` guard): any global, read through one
                    // aggregate location, so a list it returns is the global's own (followed) list, not an unfollowed copy.
                    // The image lists `global.vars` itself as a global named "vars": the guard excludes it.
                    let vars_name = m.name_texts.get(b"vars".as_slice()).copied();
                    let locs: Vec<u32> = (0..m.global_loc.len())
                        .filter(|&g| Some(m.image.globals[g].name.0) != vars_name)
                        .map(|g| m.global_loc[g])
                        .collect();
                    let a = m.agg(&locs, queue);
                    v = m.hier.join(v, self.read_loc(m, a));
                    v = m.hier.join(v, AVal::NULLV);
                    if key.has(NUM) {
                        v = m.hier.join(v, AVal::STRV);
                    }
                    prov = a;
                } else {
                    // A computed global name: opaque, as above (`global.vars["vars"]` is the list itself).
                    if m.gvars_reads.len() < 64 && !m.gvars_reads.iter().any(|e| (e.0, e.1) == (p, pc as u32)) {
                        m.gvars_reads.push((p, pc as u32, key));
                    }
                    v = m.hier.join(v, m.opaque());
                    v = m.hier.join(v, AVal::bits(GVARS));
                    prov = m.root(Cat::ListElement, p, pc as u32);
                }
            }
        }
        if list.has(LIST) {
            // A number reads an item (an alist's value too); any other key an assoc value, or null.
            let num = key.has(NUM) || key.bits & OPAQUE == OPAQUE;
            let other = key.bits & !NUM != 0;
            let alist = m.members(list).iter().any(|&c| c != TOP_CELL && m.hier.cells.borrow_mut().flags_of(c) & CELL_ALIST != 0);
            let e = self.elems(m, p, pc, list, num, other || (num && alist));
            v = m.hier.join(v, e.v);
            if other || alist {
                v = m.hier.join(v, AVal::NULLV);
            }
            if e.prov != NOPROV {
                prov = e.prov;
            }
        }
        if list.has(OBJ) {
            v = m.hier.join(v, m.opaque());
            prov = m.root(Cat::Operator, p, pc as u32);
        }
        if list.has(STR) {
            v = m.hier.join(v, AVal::STRV);
        }
        if list.has(RES | INST | HIDDEN | TYPE | PROC) {
            v = m.hier.join(v, m.opaque());
            prov = m.root(Cat::HostResult, p, pc as u32);
        }
        let _ = queue;
        SV::of(v, prov)
    }

    #[allow(clippy::too_many_arguments)]
    fn index_write(&mut self, m: &mut Model, p: u32, pc: usize, list: AVal, key_sv: SV, v: SV, queue: &mut VecDeque<u32>) {
        let key = key_sv.v;
        if list.has(VARS) {
            if key.one_text().is_some() && key.bits & !STR == 0 {
                self.field_write(m, p, pc, AVal::obj(list.vars), key.s, v, queue);
            } else {
                // A key that is only ever a literal text reaches only the fields some literal names.
                let literal = key.has(STR) && key.s == LIT && key.bits & !(STR | NULL) == 0;
                // A list that may also be an ordinary list (an element, a host result: any list once a `vars` list
                // escaped) is counted apart from a store into a list read as `x.vars` or known to be one.
                let untracked = !self.vars_chain && list.bits & !(VARS | GVARS | NULL) != 0;
                let kind = if literal {
                    EscKind::VarsByLiteralName
                } else if untracked {
                    EscKind::UntrackedListByName
                } else {
                    EscKind::VarsByName
                };
                m.note_escape(kind, p, pc as u32, list.vars, v.v);
                m.note_escape_key(kind, p, pc as u32, key_sv.prov);
                let locs = m.by_name_locs(list.vars, literal);
                // Every store of a by-name site class writes the same (often 27 000) fields: skip one that adds nothing to what
                // an earlier store to the same set wrote (each field already holds it; the refinement below is monotone).
                let key = (locs.as_ptr() as usize, locs.len());
                let mut v = v;
                if locs.len() > crate::model::BYNAME_FOLLOW && v.v.has(LIST) {
                    // Too wide to follow a list into each field (and the same lists would be joined into all of them).
                    self.escape(m, AVal::list(v.v.lst), ListEsc::ByNameStore, queue);
                    v.v.lst = TOP_SET;
                }
                let prev = m.byname_written.get(&key).copied().unwrap_or(AVal::BOT);
                let joined = m.hier.join(prev, v.v);
                let fresh = joined != prev;
                if fresh {
                    m.byname_written.insert(key, joined);
                }
                for l in locs.iter().filter(|_| fresh) {
                    self.write_loc(m, *l, v.v, v.prov, true, queue);
                }
                self.ev(p, pc, Event::FieldWrite { recv: AVal::obj(list.vars), locs: locs.iter().take(2).copied().collect(), value: v.v });
            }
        }
        if list.has(GVARS) {
            if key.one_text().is_some() && key.bits & !STR == 0 {
                if let Some(&g) = m.global_by_name.get(&key.s) {
                    let l = m.global_loc[g as usize];
                    self.write_loc(m, l, v.v, v.prov, false, queue);
                }
            } else {
                // Explicit only when the list is `global.vars` and nothing else (`D.vars[k]` stores are counted above).
                let kind = if list.bits & !(GVARS | NULL) != 0 { EscKind::UntrackedListByName } else { EscKind::GlobalVarsByName };
                m.note_escape(kind, p, pc as u32, ANY, v.v);
                m.note_escape_key(kind, p, pc as u32, key_sv.prov);
                // A name that is always a literal text reaches only the globals some literal names.
                let literal = key.has(STR) && key.s == LIT && key.bits & !(STR | NULL) == 0;
                for i in 0..m.global_loc.len() {
                    if literal && !m.literal_names.contains(&m.image.globals[i].name.0) {
                        continue;
                    }
                    let l = m.global_loc[i];
                    self.write_loc(m, l, v.v, v.prov, true, queue);
                }
            }
        }
        if list.has(LIST) {
            // A number key stores an item (in an alist, a key and a value); any other key adds the key and stores the value.
            let num = key.has(NUM);
            let other = key.bits & !NUM != 0;
            let alist = m.members(list).iter().any(|&c| c != TOP_CELL && m.hier.cells.borrow_mut().flags_of(c) & CELL_ALIST != 0);
            if num {
                if alist {
                    self.store_elem(m, list, v, true, queue);
                    self.store_elem(m, list, SV::of(AVal::NUMV, NOPROV), false, queue);
                } else {
                    self.store_elem(m, list, v, false, queue);
                }
            }
            if other {
                self.store_elem(m, list, SV::of(key.without(NUM), NOPROV), false, queue);
                self.store_elem(m, list, v, true, queue);
            }
        }
        if list.has(OBJ | RES | INST | HIDDEN | TYPE | PROC) {
            // `operator[]=` or a host object: not followed.
            self.escape(m, v.v, ListEsc::IntoUntrackedList, queue);
            self.escape(m, key, ListEsc::IntoUntrackedList, queue);
        }
    }

    // ---- calls

    /// The procs a call of `name` on receiver `recv` reaches, and whether a host built-in can run instead (no definition on
    /// the chain, or a receiver that is not an object).
    fn dispatch(&self, m: &Model, recv: AVal, name: &[u8]) -> (Vec<u32>, bool) {
        let mut out: Vec<u32> = Vec::new();
        let mut host = recv.bits & !(OBJ | NULL | TYPE) != 0;
        if recv.has(OBJ) {
            let t = m.procs.targets(m.image, &m.hier, recv.obj, name);
            // A definition on the chain (or any, for an unknown class) answers the call; else the host's built-in may.
            let chain_has = recv.obj == ANY
                || t.iter().any(|&p| m.procs.owner[p as usize].is_some_and(|o| m.hier.is_sub(recv.obj, o)));
            if !chain_has || recv.obj == ANY {
                host = true;
            }
            out.extend(t.iter().copied());
        }
        if recv.has(TYPE) {
            // `T.proc()` on a type path runs the static definition with the path as src.
            let t = m.procs.targets(m.image, &m.hier, if recv.ty & PRIM != 0 { ANY } else { recv.ty }, name);
            for &x in t.iter() {
                if !out.contains(&x) {
                    out.push(x);
                }
            }
        }
        (out, host)
    }

    /// Enter each target with `src` and the arguments; the joined return values.
    #[allow(clippy::too_many_arguments)]
    /// A call of one of the guard's dispatch procs (`guard`), modelled at its site: the procs the guard admits for the site's receiver
    /// and proc value (a name in `callable_procs()`, a path in `callable_paths()`), grouped by their parameters' checks and called with the
    /// site's arguments narrowed to them (null always fits). An admin's call also reaches any proc of the receiver (any global proc) with
    /// no arguments. Records whether the site's proc value was bounded without the guard (`Model::guarded_sites`).
    fn guarded_call(&mut self, m: &mut Model, p: u32, pc: usize, g: u32, args: &[SV], queue: &mut VecDeque<u32>) -> SV {
        let global_admin = Some(g) == m.guard.global_admin;
        let global = global_admin || Some(g) == m.guard.global_named;
        let admin = global_admin || Some(g) == m.guard.admin;
        let listed = Some(g) != m.guard.named;
        let at = |i: usize| args.get(i).map(|a| a.v).unwrap_or(AVal::BOT);
        let (recv, name, first) = if global { (AVal::NULLV, at(0), 1) } else { (at(0), at(1), 2) };
        let rest: Vec<SV> = args.iter().skip(first).copied().collect();
        // The list form's elements (the guard refuses a named entry, so only positions).
        let elems = if listed { rest.first().map(|a| self.arglist_value(m, p, pc, a.v)) } else { None };
        let class = (recv.has(OBJ) && recv.obj != ANY).then_some(recv.obj);
        let related = |m: &Model, q: u32| -> bool {
            match (class, m.procs.owner[q as usize]) {
                (_, None) => global,
                (_, Some(_)) if global => false,
                (Some(c), Some(o)) => m.hier.is_sub(o, c) || m.hier.is_sub(c, o),
                (None, Some(_)) => true,
            }
        };
        let mut bounded = true;
        // (target, its parameters' checks)
        let mut found: Vec<(u32, crate::guard::Sig)> = Vec::new();
        if name.has(PROC) || name.bits & OPAQUE == OPAQUE {
            let qs: Vec<u32> = match name.p {
                ANY | ANY_TAKEN => {
                    bounded &= name.p != ANY && name.bits & OPAQUE != OPAQUE;
                    m.guard.paths.keys().copied().collect()
                }
                q => m.hier.psets.borrow().members(q),
            };
            for q in qs {
                if let Some(sig) = m.guard.paths.get(&q) {
                    if related(m, q) {
                        found.push((q, sig.clone()));
                    }
                }
            }
        }
        if !global && (name.has(STR) || name.bits & OPAQUE == OPAQUE) {
            let one = name.one_text().map(|t| m.image.string(rustydream_image::StrId(t)).to_vec());
            let pre = if one.is_none() && name.has(STR) { m.prefix_of(name.s).map(|b| b.to_vec()) } else { None };
            bounded &= one.is_some() || pre.is_some() || (name.s == LIT && name.bits & OPAQUE != OPAQUE);
            let keys: Vec<Vec<u8>> = match &one {
                Some(t) => vec![crate::hier::name_key(t)],
                None => m.guard.names.keys().filter(|k| pre.as_ref().is_none_or(|pr| k.starts_with(pr))).cloned().collect(),
            };
            for k in keys {
                let Some(rows) = m.guard.names.get(&k) else { continue };
                let qs: Vec<u32> = m.procs.by_key.get(&k).cloned().unwrap_or_default();
                for q in qs {
                    let Some(o) = m.procs.owner[q as usize] else { continue };
                    if !related(m, q) {
                        continue;
                    }
                    // The row the guard picks for a receiver running `q`: the most derived row type `q`'s owner is under.
                    if let Some((_, sig)) = rows.iter().find(|(t, _)| m.hier.is_sub(o, *t)) {
                        found.push((q, sig.clone()));
                    }
                }
            }
        }
        m.guarded_sites.entry((p, pc as u32)).and_modify(|b| *b &= bounded).or_insert(bounded);
        let fit = |m: &Model, v: AVal, want: Option<u32>| -> AVal {
            match want {
                None => v,
                Some(t) => {
                    let n = Self::narrow(m, v, Narrow::Type(t), true);
                    if v.has(NULL) {
                        m.hier.join(n, AVal::NULLV)
                    } else {
                        n
                    }
                }
            }
        };
        let mut by_sig: HashMap<crate::guard::Sig, Vec<u32>> = HashMap::new();
        for (q, sig) in found {
            by_sig.entry(sig).or_default().push(q);
        }
        let mut groups: Vec<(crate::guard::Sig, Vec<u32>)> = by_sig.into_iter().collect();
        groups.sort();
        let src = if global { None } else { Some(recv) };
        let mut r = AVal::BOT;
        let mut prov = NOPROV;
        for (sig, mut ts) in groups {
            ts.sort_unstable();
            ts.dedup();
            let cargs: Vec<SV> = match &elems {
                Some(e) => {
                    let ev = m.hier.join(e.v, AVal::NULLV);
                    let mut v: Vec<SV> = sig.iter().map(|w| SV::of(fit(m, ev, *w), e.prov)).collect();
                    // Positions beyond the parameters: the target's `args`.
                    v.push(SV::of(ev, e.prov));
                    v
                }
                None => rest.iter().enumerate().map(|(i, a)| SV::of(fit(m, a.v, sig.get(i).copied().flatten()), a.prov)).collect(),
            };
            let x = self.call(m, p, pc, &ts, src, &cargs, false, false, false, queue);
            r = m.hier.join(r, x.v);
            prov = x.prov;
        }
        if admin {
            // Any proc of the receiver (any global proc), with no arguments: its parameters keep their defaults.
            let all: Vec<u32> = m.all_procs.iter().copied().filter(|&q| related(m, q) && !m.guard.home.contains(&q)).collect();
            let x = self.call(m, p, pc, &all, src, &[], false, false, false, queue);
            r = m.hier.join(r, x.v);
            prov = x.prov;
        }
        SV::of(r, prov)
    }

    /// A call of a slot dispatcher (`safe_call(PROC_REF(x), ...)`): the proc its slot names, called here with the arguments after the
    /// slot (a `PROC_REF()` on the caller's own type, or a `GLOBAL_PROC_REF()`: the `proc_slots` lint proves the slot holds one), then the
    /// dispatcher itself for its own return. A slot the site cannot name (a forwarded slot) reaches the callable procs, still bounded.
    fn slot_site_call(&mut self, m: &mut Model, p: u32, pc: usize, d: u32, i: usize, recv: Option<usize>, passed: Option<&[usize]>, listed: Option<usize>, src: Option<AVal>, args: &[SV], queue: &mut VecDeque<u32>) -> SV {
        let slot = args.get(i).map(|a| a.v).unwrap_or(AVal::BOT);
        // The arguments the dispatcher passes on: everything after the slot, the listed parameters (null when the site gave none), or
        // one list parameter passed as `arglist(L)` (bound like any `f(arglist(L))`).
        let rest: Vec<SV> = match (listed, passed) {
            (Some(j), _) => vec![args.get(j).copied().unwrap_or(SV::of(AVal::NULLV, NOPROV))],
            (None, None) => args.iter().skip(i + 1).copied().collect(),
            (None, Some(ps)) => ps.iter().map(|&j| args.get(j).copied().unwrap_or(SV::of(AVal::NULLV, NOPROV))).collect(),
        };
        let spread = listed.is_some();
        // The receiver: an argument (`call_output(D, ...)`, `INVOKE_ASYNC(obj, ...)`), or the calling proc's src (`safe_call()`).
        let class = match recv {
            Some(r) => args.get(r).map(|a| a.v).filter(|v| v.has(OBJ) && v.obj != ANY).map(|v| v.obj),
            None => m.procs.owner[p as usize],
        };
        let related = |m: &Model, q: u32| match (class, m.procs.owner[q as usize]) {
            (Some(c), Some(o)) => m.hier.is_sub(o, c) || m.hier.is_sub(c, o),
            (None, Some(_)) => true,
            (_, None) => false,
        };
        let mut globals: Vec<u32> = Vec::new();
        let mut members: Vec<u32> = Vec::new();
        if slot.has(PROC) || slot.bits & OPAQUE == OPAQUE {
            match slot.p {
                ANY | ANY_TAKEN => globals.extend(m.guard.paths.keys().copied().filter(|&q| m.procs.owner[q as usize].is_none())),
                q => globals.extend(m.hier.psets.borrow().members(q).into_iter().filter(|&q| m.procs.owner[q as usize].is_none())),
            }
        }
        if slot.has(STR) || slot.bits & OPAQUE == OPAQUE {
            let keys: Vec<Vec<u8>> = match slot.one_text() {
                Some(t) => vec![crate::hier::name_key(m.image.string(rustydream_image::StrId(t)))],
                None => m.guard.names.keys().cloned().collect(),
            };
            for k in keys {
                members.extend(m.procs.by_key.get(&k).cloned().unwrap_or_default().into_iter().filter(|&q| related(m, q)));
            }
        }
        globals.sort_unstable();
        globals.dedup();
        members.sort_unstable();
        members.dedup();
        if !globals.is_empty() {
            self.call(m, p, pc, &globals, None, &rest, spread, false, false, queue);
        }
        if !members.is_empty() {
            let on = match recv {
                Some(r) => args.get(r).map(|a| a.v),
                None => class.map(AVal::obj),
            };
            self.call(m, p, pc, &members, on, &rest, spread, false, false, queue);
        }
        self.in_slot_site = true;
        let r = self.call(m, p, pc, &[d], src, args, false, false, false, queue);
        self.in_slot_site = false;
        r
    }

    fn call(&mut self, m: &mut Model, p: u32, pc: usize, targets: &[u32], src: Option<AVal>, args: &[SV], arglist: bool, host: bool, dynamic: bool, queue: &mut VecDeque<u32>) -> SV {
        if !arglist && targets.len() == 1 && m.guard.home.contains(&targets[0]) {
            return self.guarded_call(m, p, pc, targets[0], args, queue);
        }
        if !arglist && targets.len() == 1 {
            if let Some((i, recv, passed, listed)) = m.guard.slot_sites.get(&targets[0]).cloned() {
                if !self.in_slot_site {
                    return self.slot_site_call(m, p, pc, targets[0], i, recv, passed.as_deref(), listed, src, args, queue);
                }
            }
        }
        let mut r = AVal::BOT;
        let mut prov = NOPROV;
        let skip = false;
        // `f(arglist(L))`: every parameter takes L's assoc values (named arguments) and items (positional ones; a
        // named-argument package's items are only the names and positions).
        let packed: Option<SV> = if arglist && !targets.is_empty() { Some(self.arglist_value(m, p, pc, args.first().map(|a| a.v).unwrap_or(AVal::NULLV))) } else { None };
        // `f(a, b = x)` compiles to a package the instruction before builds: bind its entries one by one when every key is known.
        let bound: Option<Vec<(PackKey, SV)>> = match (&self.last_pack, packed) {
            (Some((pp, ppc, entries)), Some(_)) if *pp == p && ppc + 1 == pc && entries.iter().all(|(k, _)| *k != PackKey::Unknown) => Some(entries.clone()),
            _ => None,
        };
        if bound.is_some() {
            m.calls_bound += 1;
        } else if packed.is_some() {
            m.calls_packed += 1;
        }
        let wide = !skip && targets.len() > crate::model::WIDE_CALL;
        if wide {
            // Through the target set's shared slots: one write per argument, not one per target.
            self.stat_targets += 1;
            let g = m.wide_group(targets, queue);
            let slots = m.groups[g as usize].slots.clone();
            if let Some(s) = src {
                self.write_loc(m, slots[1], s, NOPROV, false, queue);
            }
            if let Some(a) = packed {
                for &l in &slots[2..] {
                    self.write_loc(m, l, a.v, a.prov, false, queue);
                }
            } else {
                let last = *slots.last().unwrap();
                for (i, a) in args.iter().enumerate() {
                    let l = slots.get(i + 2).copied().filter(|&l| l != last).unwrap_or(last);
                    self.write_loc(m, l, a.v, a.prov, false, queue);
                }
            }
            let x = self.read_loc(m, slots[0]);
            r = m.hier.join(r, x);
            prov = slots[0];
        }
        if !skip && !wide {
            self.stat_targets += targets.len() as u64;
            for &t in targets {
                if let Some(s) = src {
                    let mut s = s;
                    if let Some(o) = m.procs.owner[t as usize] {
                        // A type proc runs only on an object of its type (the host refuses any other receiver): only the object
                        // part of the receiver reaches its `src`, narrowed to the owner.
                        s = AVal { bits: s.bits & (OBJ | NULL), ..s }.norm();
                        if s.has(OBJ) {
                            s.obj = m.hier.meet(s.obj, o);
                        }
                    }
                    let l = m.src_loc(t);
                    self.write_loc(m, l, s, NOPROV, false, queue);
                }
                let np = m.image.procs[t as usize].params.len();
                if let Some(entries) = bound.as_ref() {
                    // Each entry to its own parameter, as DM binds them: a position to that parameter, a name to the parameter of
                    // that name; an entry naming no parameter of this target goes to its `args` beyond the parameters.
                    let params = &m.image.procs[t as usize].params;
                    let mut used = vec![false; entries.len()];
                    for i in 0..np {
                        let name = m.image.string(params[i].name);
                        let mut v = AVal::BOT;
                        let mut pv = NOPROV;
                        for (j, (k, e)) in entries.iter().enumerate() {
                            let hit = match *k {
                                PackKey::Pos(n) => n as usize == i + 1,
                                PackKey::Name(s) => m.image.string(rustydream_image::StrId(s)) == name,
                                PackKey::Unknown => false,
                            };
                            if hit {
                                used[j] = true;
                                v = m.hier.join(v, e.v);
                                pv = e.prov;
                            }
                        }
                        if v.is_bot() {
                            v = crate::model::const_kind(&params[i].default);
                        }
                        let l = m.arg_loc(t, i as u32).unwrap();
                        self.write_loc(m, l, v, pv, false, queue);
                    }
                    let el = m.extra_loc[t as usize];
                    for (j, (_, e)) in entries.iter().enumerate() {
                        if !used[j] {
                            self.write_loc(m, el, e.v, e.prov, false, queue);
                        }
                    }
                } else if let Some(a) = packed {
                    for i in 0..np as u32 {
                        let l = m.arg_loc(t, i).unwrap();
                        self.write_loc(m, l, a.v, a.prov, false, queue);
                    }
                    let el = m.extra_loc[t as usize];
                    self.write_loc(m, el, a.v, a.prov, false, queue);
                } else {
                    for a in args.iter().skip(np) {
                        let el = m.extra_loc[t as usize];
                        self.write_loc(m, el, a.v, a.prov, false, queue);
                    }
                    for i in 0..np {
                        let l = m.arg_loc(t, i as u32).unwrap();
                        let (v, pv) = match args.get(i) {
                            Some(a) => (a.v, a.prov),
                            None => (crate::model::const_kind(&m.image.procs[t as usize].params[i].default), NOPROV),
                        };
                        self.write_loc(m, l, v, pv, false, queue);
                    }
                }
                let rl = m.ret_loc(t);
                let x = self.read_loc(m, rl);
                r = m.hier.join(r, x);
                prov = rl;
            }
        }
        if host || (dynamic && targets.is_empty()) {
            let unfollowed = dynamic && targets.is_empty();
            for a in args {
                if unfollowed {
                    self.escape(m, a.v, ListEsc::UnfollowedCall, queue);
                } else {
                    self.escape_vars_only(m, a.v, queue);
                    // A host proc's result can be a list it was passed.
                    if a.v.has(LIST) {
                        r = m.hier.join(r, AVal::list(a.v.lst));
                    }
                }
            }
            let o = m.opaque();
            r = m.hier.join(r, o);
            prov = m.root(if dynamic { Cat::DynamicCall } else { Cat::HostResult }, p, pc as u32);
        }
        if skip {
            // Limited: the site's targets are assumed bounded; its value is still unknown.
            let o = m.opaque();
            r = m.hier.join(r, o);
            prov = m.root(Cat::DynamicCall, p, pc as u32);
        }
        // A wide call's event keeps two targets (enough to say it is not devirtualisable).
        let kept = if wide { &targets[..2] } else { targets };
        let recv_known = src.is_some_and(|s| s.has(OBJ) && s.obj != ANY && s.bits & !(OBJ | NULL) == 0);
        let recv = if recv_known { src.unwrap().obj } else { ANY };
        self.ev(p, pc, Event::Call { targets: kept.to_vec(), dynamic, host, wide, recv_known, recv });
        SV::of(r, prov)
    }

    /// `L.name(args)` for a list's own procs: what each one stores and returns.
    #[allow(clippy::too_many_arguments)]
    fn list_proc(&mut self, m: &mut Model, p: u32, pc: usize, recv: AVal, name: &[u8], args: &[SV], arglist: bool, queue: &mut VecDeque<u32>) -> AVal {
        let list = AVal::list(recv.lst);
        let args: Vec<SV> = if arglist { vec![self.arglist_value(m, p, pc, args.first().map(|a| a.v).unwrap_or(AVal::NULLV))] } else { args.to_vec() };
        match name {
            b"Add" => {
                for a in &args {
                    self.add_into(m, p, pc, list, *a, queue);
                }
                AVal::NULLV
            }
            b"Insert" => {
                for a in args.iter().skip(if arglist { 0 } else { 1 }) {
                    self.add_into(m, p, pc, list, *a, queue);
                }
                AVal::NUMV
            }
            b"Copy" => {
                let flags = m.members(list).iter().fold(0u8, |f, &c| if c == TOP_CELL { f } else { f | (m.hier.cells.borrow_mut().flags_of(c) & CELL_ALIST) });
                let out = self.new_list(m, p, pc, 0, flags);
                let items = self.elems(m, p, pc, list, true, false);
                let vals = self.elems(m, p, pc, list, false, true);
                self.store_elem(m, out, items, false, queue);
                self.store_elem(m, out, vals, true, queue);
                out
            }
            b"Join" => AVal::STRV,
            b"Swap" => AVal::NULLV,
            _ => AVal::NUMV,
        }
    }

    /// Enter every `operator` proc an object of `obj`'s class can run, with `obj` as `src` and `arg`: which operator the
    /// instruction picks is not modelled, so all of them take the argument (their results stay opaque at the caller).
    #[allow(clippy::too_many_arguments)]
    fn operator_call(&mut self, m: &mut Model, p: u32, pc: usize, obj: AVal, arg: AVal, queue: &mut VecDeque<u32>) {
        let c = obj.obj;
        let targets = match self.operators.get(&c) {
            Some(t) => t.clone(),
            None => {
                let mut t: Vec<u32> = Vec::new();
                let keys: Vec<Vec<u8>> = m.procs.by_key.keys().filter(|k| k.starts_with(b"operator")).cloned().collect();
                for k in keys {
                    t.extend(m.procs.targets(m.image, &m.hier, c, &k).iter().copied());
                }
                t.sort_unstable();
                t.dedup();
                let t: std::rc::Rc<[u32]> = t.into();
                self.operators.insert(c, t.clone());
                t
            }
        };
        if !targets.is_empty() {
            let src = AVal { bits: OBJ, ..obj }.norm();
            self.call(m, p, pc, &targets, Some(src), &[SV::of(arg, NOPROV)], false, false, false, queue);
        }
    }

    fn parents(m: &Model, p: u32) -> Vec<u32> {
        let image = m.image;
        let d = &image.procs[p as usize];
        let Some(name) = d.name else { return Vec::new() };
        match d.owner {
            ProcOwner::Type(owner) => {
                let listed = &image.types[owner.index()].procs;
                if let Some(at) = listed.iter().position(|x| x.0 == p) {
                    for q in &listed[at + 1..] {
                        let qd = &image.procs[q.index()];
                        if qd.name == Some(name) && qd.is_verb == d.is_verb {
                            return vec![q.0];
                        }
                    }
                }
                let Some(parent) = image.types[owner.index()].parent else { return Vec::new() };
                let mut t = m.procs.targets(image, &m.hier, parent.0, image.string(name)).to_vec();
                // Only the chain's definition: the ones below `parent` are not reached by `..()`.
                t.retain(|&q| m.procs.owner[q as usize].is_some_and(|o| m.hier.is_sub(parent.0, o)));
                t.truncate(1);
                t
            }
            _ => {
                // A global or world proc redefined: every other definition of the same path.
                let path = d.path;
                (0..image.procs.len() as u32).filter(|&q| q != p && image.procs[q as usize].path == path && path.is_some()).collect()
            }
        }
    }

    // ---- one instruction

    /// Execute one instruction; false when the block ends here (its successors are in `out`).
    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, m: &mut Model, p: u32, pc: usize, insn: &rustydream_image::Insn, st: &mut St, queue: &mut VecDeque<u32>, out: &mut Vec<(usize, St)>) -> bool {
        let op = insn.opcode;
        let var = || match insn.operands.iter().find(|o| matches!(o, Operand::Var(_))) {
            Some(Operand::Var(v)) => Some(v.clone()),
            _ => None,
        };
        let tgt = |i: usize| -> usize {
            match insn.operands.get(i) {
                Some(Operand::Target(t)) => *t as usize,
                Some(Operand::Word(w)) => *w as usize,
                _ => usize::MAX,
            }
        };
        match op {
            0x84 | 0x85 => {}
            0x02 => {
                // Format: a text made from a template. Its literal beginning (before the first slot) is kept, so a call by the name it
                // makes (`call(D, "set_[v]")`) reaches only the procs whose name begins with it (`lattice::PFX`).
                let n = word(insn, 1) as usize;
                let _ = self.popn(st, m, n);
                let pre = match insn.operands.first() {
                    Some(Operand::Str(t)) => {
                        let b = m.image.string(*t);
                        b[..b.iter().position(|&c| c == 0xff).unwrap_or(b.len())].to_vec()
                    }
                    _ => Vec::new(),
                };
                let v = m.prefix_text(&pre);
                self.push(st, SV::of(v, NOPROV));
            }
            0x60 => {
                let Some(Operand::Value(v)) = insn.operands.first() else { return true };
                let k = crate::model::const_kind(&v.constant);
                let fact = match v.constant {
                    rustydream_image::Const::Number(bits) => {
                        let f = f32::from_bits(bits);
                        if f >= 1.0 && f.fract() == 0.0 && f < 65536.0 { Fact::Int(f as u32) } else { Fact::None }
                    }
                    _ => Fact::None,
                };
                self.push(st, SV { v: k, prov: NOPROV, fact });
            }
            0x50 => self.push(st, SV { v: AVal::NUMV, prov: NOPROV, fact: Fact::Int(word(insn, 0)) }),
            0x33 => {
                let Some(v) = var() else { return true };
                let r = self.read_var(m, p, pc, &v, st, queue);
                self.push(st, r);
            }
            0x34 | 0x35 => {
                let Some(v) = var() else { return true };
                let x = if op == 0x34 { self.pop(st, m) } else { st.stack.last().copied().unwrap_or(SV::of(m.opaque(), NOPROV)) };
                let x = SV { fact: Fact::None, ..x };
                self.write_var(m, p, pc, &v, x, st, queue);
            }
            0x45..=0x4e | 0x177 => {
                let Some(v) = var() else { return true };
                let rhs = self.pop(st, m);
                let old = self.read_place(m, p, pc, &v, st, queue);
                let new = self.augment(m, p, pc, op, old.v, rhs.v, queue);
                self.ev(p, pc, Event::Arith { op, a: old.v, b: rhs.v });
                st.eval = new.v;
                let prov = if new.prov != NOPROV { new.prov } else if rhs.prov != NOPROV { rhs.prov } else { old.prov };
                self.write_place(m, p, pc, &v, SV::of(new.v, prov), st, queue);
            }
            0x62..=0x67 => {
                let Some(v) = var() else { return true };
                let old = self.read_place(m, p, pc, &v, st, queue);
                self.ev(p, pc, Event::Arith { op, a: old.v, b: AVal::NUMV });
                let new = if old.v.has(OBJ) {
                    let o = m.opaque();
                    self.root_sv(m, Cat::Operator, p, pc, o)
                } else {
                    SV::of(AVal::NUMV, NOPROV)
                };
                self.write_place(m, p, pc, &v, new, st, queue);
                match op {
                    0x62 | 0x64 => self.push(st, new),
                    0x63 | 0x65 => {
                        let mut o = old;
                        o.v = AVal { bits: o.v.bits & !STR, ..o.v }.norm();
                        if o.v.has(NULL) {
                            o.v = o.v.without(NULL).with(NUM);
                        }
                        o.fact = Fact::None;
                        self.push(st, o)
                    }
                    _ => {}
                }
            }
            0x51 => {
                self.pop(st, m);
            }
            0xfb => {
                let k = word(insn, 0) as usize;
                self.popn(st, m, k);
            }
            0x13c => {
                let t = st.stack.last().copied().unwrap_or(SV::of(m.opaque(), NOPROV));
                self.push(st, t);
            }
            0x13f => {
                let e = st.eval;
                self.push(st, SV::of(e, NOPROV));
            }
            0x142 => st.cache_saved.push(st.cache),
            0x143 => st.cache = st.cache_saved.pop().unwrap_or_else(|| m.opaque()),
            0x15b => st.key_saved.push(st.key),
            0x15c => st.key = st.key_saved.pop().unwrap_or_else(|| m.opaque()),
            0x0d => {
                let v = self.pop(st, m);
                st.flag = v.fact;
            }
            0x0e => {
                let v = self.pop(st, m);
                let fact = match v.fact {
                    Fact::Var(s) => Fact::Is(s, Narrow::Truthy, false),
                    Fact::Is(s, n, pos) => Fact::Is(s, n, !pos),
                    Fact::None | Fact::Int(_) => Fact::None,
                };
                self.push(st, SV { v: AVal::NUMV, prov: NOPROV, fact });
            }
            0x36 => {
                let f = st.flag;
                self.push(st, SV { v: AVal::NUMV, prov: NOPROV, fact: f });
            }
            0x9e => {
                let v = self.pop(st, m);
                let fact = match v.fact {
                    Fact::Var(s) => Fact::Is(s, Narrow::Null, true),
                    _ => Fact::None,
                };
                self.push(st, SV { v: AVal::NUMV, prov: NOPROV, fact });
            }
            0x147 | 0xf5 | 0x9f | 0xa0 => {
                let x = self.pop(st, m);
                let k = match op {
                    0x147 => LIST | VARS | GVARS,
                    0xf5 => TYPE,
                    0x9f => NUM,
                    _ => STR,
                };
                let fact = match x.fact {
                    Fact::Var(s) => Fact::Is(s, Narrow::Kind(k), true),
                    _ => Fact::None,
                };
                self.push(st, SV { v: AVal::NUMV, prov: NOPROV, fact });
            }
            0xf6 => {
                // `ispath(a, b)`: true only for a type path (below `b`).
                self.pop(st, m);
                let x = self.pop(st, m);
                let fact = match x.fact {
                    Fact::Var(s) => Fact::Is(s, Narrow::KindSome(TYPE), true),
                    _ => Fact::None,
                };
                self.push(st, SV { v: AVal::NUMV, prov: NOPROV, fact });
            }
            0x7d => {
                let t = self.pop(st, m);
                let x = self.pop(st, m);
                let fact = match x.fact {
                    Fact::Var(s) if t.v.bits == TYPE && t.v.ty != ANY => Fact::Is(s, Narrow::Type(t.v.ty), true),
                    _ => Fact::None,
                };
                self.push(st, SV { v: AVal::NUMV, prov: NOPROV, fact });
            }
            0x13 | 0x14 | 0x15 | 0x16 | 0x17 | 0x149 => {
                let x = self.pop(st, m);
                let root = match op {
                    0x14 => m.cls_of("/mob"),
                    0x15 => m.cls_of("/obj"),
                    0x16 => m.cls_of("/area"),
                    0x17 => m.cls_of("/turf"),
                    0x149 => m.cls_of("/atom/movable"),
                    _ => m.cls_of("/atom"),
                };
                st.flag = match x.fact {
                    Fact::Var(s) if root != ANY => Fact::Is(s, Narrow::Type(root), true),
                    _ => Fact::None,
                };
            }
            0x37 | 0x71 => {
                // Teq: compare the popped value with the one under it (kept), into the flag. `if(x == "t")` compiles to it, so
                // a slot compared with one constant text gets a fact (`Narrow::Text`), as the pushing form (0x140) does below.
                let b = self.pop(st, m);
                let a = st.stack.last().copied();
                let text = |v: &SV| if v.v.bits == STR { v.v.one_text() } else { None };
                st.flag = match a {
                    Some(a) => match (a.fact, b.fact) {
                        (Fact::Var(s), _) if text(&b).is_some() => Fact::Is(s, Narrow::Text(text(&b).unwrap()), true),
                        (_, Fact::Var(s)) if text(&a).is_some() => Fact::Is(s, Narrow::Text(text(&a).unwrap()), true),
                        _ => Fact::None,
                    },
                    None => Fact::None,
                };
            }
            0xa9 => {
                let k = if word(insn, 0) == 11 { 3 } else { 2 };
                self.popn(st, m, k);
                st.flag = Fact::None;
            }
            0x38 | 0x39 | 0x3a | 0x3b | 0x3c | 0x140 | 0x141 => {
                let b = self.pop(st, m);
                let a = self.pop(st, m);
                if matches!(op, 0x39..=0x3c) {
                    self.ev(p, pc, Event::Arith { op, a: a.v, b: b.v });
                }
                // `x == "t"` / `x != "t"` with `x` a slot and `"t"` one constant text: a fact on the slot.
                let fact = if matches!(op, 0x38 | 0x140 | 0x141) {
                    let text = |v: &SV| if v.v.bits == STR { v.v.one_text() } else { None };
                    match (a.fact, b.fact) {
                        (Fact::Var(s), _) if text(&b).is_some() => Fact::Is(s, Narrow::Text(text(&b).unwrap()), op == 0x140),
                        (_, Fact::Var(s)) if text(&a).is_some() => Fact::Is(s, Narrow::Text(text(&a).unwrap()), op == 0x140),
                        _ => Fact::None,
                    }
                } else {
                    Fact::None
                };
                self.push(st, SV { v: AVal::NUMV, prov: NOPROV, fact });
            }
            0x3e | 0x3f | 0x40 | 0x41 | 0x42 | 0x6a | 0x7e | 0x7f | 0x80 | 0x82 | 0x83 => {
                let b = self.pop(st, m);
                let a = self.pop(st, m);
                self.ev(p, pc, Event::Arith { op, a: a.v, b: b.v });
                let r = self.binary(m, p, pc, op, a.v, b.v, queue);
                self.push(st, r);
            }
            0x3d => {
                let a = self.pop(st, m);
                self.ev(p, pc, Event::Arith { op, a: a.v, b: AVal::NUMV });
                let r = if a.v.has(OBJ) {
                    let o = m.opaque();
                    self.root_sv(m, Cat::Operator, p, pc, o)
                } else {
                    SV::of(AVal::NUMV, NOPROV)
                };
                self.push(st, r);
            }
            // ---- control
            0x0f | 0xf8 => {
                out.push((tgt(0), st.clone()));
                return false;
            }
            0x10 | 0x11 | 0xf9 | 0xfa => {
                let jump_on_true = matches!(op, 0x10 | 0xf9);
                let f = st.flag;
                let mut a = st.clone();
                Self::apply(m, &mut a, f, jump_on_true);
                out.push((tgt(0), a));
                let mut b = st.clone();
                Self::apply(m, &mut b, f, !jump_on_true);
                out.push((pc + 1, b));
                return false;
            }
            0xb2 | 0xb3 => {
                // JmpOr: jump keeping a truthy top; JmpAnd: jump keeping a falsy top. Fall through pops it.
                let top = st.stack.last().copied().unwrap_or(SV::of(m.opaque(), NOPROV));
                let jump_truthy = op == 0xb2;
                let fact = match top.fact {
                    Fact::Var(s) => Fact::Is(s, Narrow::Truthy, true),
                    f => f,
                };
                let mut a = st.clone();
                Self::apply(m, &mut a, fact, jump_truthy);
                if let Some(t) = a.stack.last_mut() {
                    t.v = Self::narrow(m, t.v, Narrow::Truthy, jump_truthy);
                }
                out.push((tgt(0), a));
                let mut b = st.clone();
                b.stack.pop();
                Self::apply(m, &mut b, fact, !jump_truthy);
                out.push((pc + 1, b));
                return false;
            }
            0x13d | 0x13e => {
                let v = self.pop(st, m);
                let mut a = st.clone();
                a.cache = AVal::NULLV;
                if op == 0x13d {
                    a.stack.push(SV::of(AVal::NULLV, NOPROV));
                }
                if let Fact::Var(s) = v.fact {
                    Self::apply(m, &mut a, Fact::Is(s, Narrow::Null, true), true);
                }
                out.push((tgt(0), a));
                let mut b = st.clone();
                b.cache = v.v.without(NULL);
                if let Fact::Var(s) = v.fact {
                    Self::apply(m, &mut b, Fact::Is(s, Narrow::Null, false), true);
                }
                out.push((pc + 1, b));
                return false;
            }
            0x78 | 0x7a => {
                self.pop(st, m);
                let mut ts = Vec::new();
                targets_of(insn, &mut ts);
                for t in ts {
                    out.push((t, st.clone()));
                }
                return false;
            }
            0x79 => {
                let mut ts = Vec::new();
                targets_of(insn, &mut ts);
                for t in ts {
                    out.push((t, st.clone()));
                }
                return false;
            }
            0xb1 => {
                let mut ts = Vec::new();
                targets_of(insn, &mut ts);
                self.popn(st, m, ts.len());
                for t in ts {
                    out.push((t, st.clone()));
                }
                return false;
            }
            0x12 => {
                let v = self.pop(st, m);
                let l = m.ret_loc(p);
                self.write_loc(m, l, v.v, v.prov, false, queue);
                return false;
            }
            0x00 => {
                let l = m.ret_loc(p);
                let d = st.dot;
                let dl = m.dot_loc(p);
                self.write_loc(m, l, d, dl, false, queue);
                return false;
            }
            0x12d | 0xc7 => {
                self.pop(st, m);
                return false;
            }
            0x25 => {
                self.pop(st, m);
                out.push((pc + 1, st.clone()));
                out.push((tgt(0), st.clone()));
                return false;
            }
            0x24 => {
                self.pop(st, m);
            }
            0x12c => {
                // The handler: the stack as it was here plus the thrown value; locals as any point of the body may leave them
                // (their whole-proc locations).
                let mut h = st.clone();
                let o = m.opaque();
                let r = m.root(Cat::Frame, p, pc as u32);
                h.stack.push(SV::of(o, r));
                for i in 0..h.locals.len() {
                    if let Some(l) = m.local_loc(p, i as u32) {
                        h.locals[i] = m.hier.join(h.locals[i], self.read_loc(m, l));
                    }
                }
                for i in 0..h.args.len() {
                    if let Some(l) = m.arg_loc(p, i as u32) {
                        h.args[i] = m.hier.join(h.args[i], self.read_loc(m, l));
                    }
                }
                h.dot = m.hier.join(h.dot, m.vals[m.dot_loc(p) as usize]);
                h.cache = m.opaque();
                h.key = m.opaque();
                h.iter = m.opaque();
                h.flag = Fact::None;
                out.push((tgt(0), h));
                out.push((pc + 1, st.clone()));
                return false;
            }
            0x12e | 0x12f => {
                out.push((tgt(0), st.clone()));
                return false;
            }
            // ---- iteration
            0x52 => {
                let kind = word(insn, 0);
                let mask = word(insn, 1) & (1 | 2 | 32 | 256);
                let container = match kind {
                    6..=8 | 13..=18 => {
                        self.popn(st, m, 2);
                        AVal::LISTV
                    }
                    19 => {
                        self.popn(st, m, 6);
                        AVal::LISTV
                    }
                    _ => self.pop(st, m).v,
                };
                let mut items = AVal::BOT;
                let mut vals = AVal::BOT;
                if container.has(VARS | GVARS) {
                    items = m.hier.join(items, AVal::STRV);
                    vals = m.hier.join(vals, m.opaque());
                }
                if container.has(LIST) {
                    let i = self.elems(m, p, pc, container, true, false);
                    let v = self.elems(m, p, pc, container, false, true);
                    items = m.hier.join(items, i.v);
                    vals = m.hier.join(vals, v.v);
                }
                if container.bits & !(VARS | GVARS | NULL | LIST) != 0 {
                    // An atom's contents, `world`, a range: anything.
                    items = m.hier.join(items, m.opaque());
                    vals = m.hier.join(vals, m.opaque());
                }
                st.iter = if mask != 0 {
                    // `for (var/obj/O in L)`: the atoms among the items.
                    let atom = m.cls_of("/atom");
                    if items.has(OBJ) && items.bits & OPAQUE != OPAQUE && items.obj != ANY { AVal::obj(m.hier.meet(items.obj, atom)) } else { AVal::obj(atom) }
                } else {
                    items
                };
                st.iterv = vals;
            }
            0x53 => {
                let e = st.iter.with(NULL);
                let r = if e.bits & OPAQUE == OPAQUE { m.root(Cat::ListElement, p, pc as u32) } else { NOPROV };
                st.flag = Fact::None;
                self.push(st, SV::of(e, r));
            }
            0x54 => {
                st.iter_saved.push(st.iter);
                st.iterv_saved.push(st.iterv);
                st.iter = AVal::BOT;
                st.iterv = AVal::BOT;
            }
            0x55 => {
                st.iter = st.iter_saved.pop().unwrap_or(AVal::BOT);
                st.iterv = st.iterv_saved.pop().unwrap_or(AVal::BOT);
            }
            0x17e => {
                let Some(v) = var() else { return true };
                let x = st.iterv.with(NULL);
                let r = if x.bits & OPAQUE == OPAQUE { self.root_sv(m, Cat::ListElement, p, pc, x) } else { SV::of(x, NOPROV) };
                self.write_var(m, p, pc, &v, r, st, queue);
            }
            0xfc | 0xfe => {
                let k = if op == 0xfc { 2 } else { 3 };
                let len = st.stack.len();
                for s in st.stack[len.saturating_sub(k)..].iter_mut() {
                    s.v = AVal::NUMV;
                    s.fact = Fact::None;
                }
            }
            0xfd | 0xff => {
                let Some(v) = var() else { return true };
                let k = if op == 0xfd { 2 } else { 3 };
                let len = st.stack.len();
                if len >= k {
                    st.stack[len - k] = SV::of(AVal::NUMV, NOPROV);
                }
                out.push((tgt(0), st.clone()));
                self.write_var(m, p, pc, &v, SV::of(AVal::NUMV, NOPROV), st, queue);
                out.push((pc + 1, st.clone()));
                return false;
            }
            // ---- calls
            0x29 | 0x2a => {
                let Some(Operand::Var(chain)) = insn.operands.first() else { return true };
                let argc = word(insn, 1);
                let (args, arglist) = if argc == 0xffff { (vec![self.pop(st, m)], true) } else { (self.popn(st, m, argc as usize), false) };
                // The receiver: the chain's last SetCache, else the register as it is.
                let mut c = chain.clone();
                while let VarRef::SetCache(a, b) = c {
                    let r = self.read_var(m, p, pc, &a, st, queue);
                    st.cache = r.v;
                    c = *b;
                }
                let recv = st.cache;
                let r = match c {
                    VarRef::DynamicProc(s) | VarRef::DynamicVerb(s) => {
                        let name = m.image.string(s).to_vec();
                        // A list's own procs (`bvm` `simple.rs` `list_proc`).
                        let listed = recv.has(LIST) && matches!(name.as_slice(), b"Add" | b"Insert" | b"Remove" | b"RemoveAll" | b"Cut" | b"Copy" | b"Find" | b"Swap" | b"Join");
                        let mut lr = AVal::BOT;
                        if listed {
                            lr = self.list_proc(m, p, pc, recv, &name, &args, arglist, queue);
                        }
                        let rest = if listed { recv.without(LIST) } else { recv };
                        if listed && rest.without(NULL).is_bot() {
                            self.ev(p, pc, Event::Call { targets: Vec::new(), dynamic: false, host: true, wide: false, recv_known: false, recv: ANY });
                            SV::of(lr, NOPROV)
                        } else {
                            let (t, host) = self.dispatch(m, rest, &name);
                            let mut out = self.call(m, p, pc, &t, Some(rest), &args, arglist, host, false, queue);
                            out.v = m.hier.join(out.v, lr);
                            out
                        }
                    }
                    VarRef::StaticProc(q) | VarRef::StaticVerb(q) => {
                        let d = &m.image.procs[q.index()];
                        if matches!(d.owner, ProcOwner::Type(_)) {
                            let name = d.name.map(|n| m.image.string(n).to_vec()).unwrap_or_default();
                            let (mut t, host) = self.dispatch(m, recv, &name);
                            if !t.contains(&q.0) && (recv.obj == ANY || t.is_empty()) {
                                t.push(q.0);
                            }
                            self.call(m, p, pc, &t, Some(recv), &args, arglist, host, false, queue)
                        } else {
                            let mut t = vec![q.0];
                            t.extend(Self::parents(m, q.0));
                            let src = if d.path.is_some_and(|s| m.image.string(s).starts_with(b"/world/")) { AVal::obj(m.world_cls) } else { AVal::NULLV };
                            self.call(m, p, pc, &t, Some(src), &args, arglist, false, false, queue)
                        }
                    }
                    _ => {
                        let o = m.opaque();
                        self.root_sv(m, Cat::Unhandled, p, pc, o)
                    }
                };
                self.push(st, r);
            }
            0x30 | 0xcd => {
                let (q, args, arglist) = if op == 0x30 {
                    let argc = word(insn, 0) as usize;
                    let q = insn.operands.iter().find_map(|o| if let Operand::Proc(q) = o { Some(q.0) } else { None });
                    (q, self.popn(st, m, argc), false)
                } else {
                    let q = insn.operands.iter().find_map(|o| if let Operand::Proc(q) = o { Some(q.0) } else { None });
                    (q, vec![self.pop(st, m)], true)
                };
                let r = match q {
                    Some(q) => self.call(m, p, pc, &[q], Some(AVal::NULLV), &args, arglist, false, false, queue),
                    None => {
                        let o = m.opaque();
                        self.root_sv(m, Cat::Unhandled, p, pc, o)
                    }
                };
                self.push(st, r);
            }
            0x2c | 0x2d | 0xc9 => {
                let (args, arglist) = match op {
                    0x2c => {
                        // `..()` passes the frame's arguments, the extra ones too.
                        let mut a: Vec<SV> = st.args.iter().map(|a| SV::of(*a, NOPROV)).collect();
                        let el = m.extra_loc[p as usize];
                        let x = self.read_loc(m, el);
                        if !x.is_bot() {
                            a.push(SV::of(x, el));
                        }
                        (a, false)
                    }
                    0x2d => (self.popn(st, m, word(insn, 0) as usize), false),
                    _ => (vec![self.pop(st, m)], true),
                };
                let t = Self::parents(m, p);
                let src = self.read_loc(m, m.src_loc(p));
                let host = t.is_empty();
                let r = self.call(m, p, pc, &t, Some(src), &args, arglist, host, false, queue);
                self.push(st, r);
            }
            0x2e | 0x2f | 0xca => {
                let (args, arglist) = match op {
                    0x2e => (st.args.iter().map(|a| SV::of(*a, NOPROV)).collect::<Vec<_>>(), false),
                    0x2f => (self.popn(st, m, word(insn, 0) as usize), false),
                    _ => (vec![self.pop(st, m)], true),
                };
                let src = self.read_loc(m, m.src_loc(p));
                let r = self.call(m, p, pc, &[p], Some(src), &args, arglist, false, false, queue);
                self.push(st, r);
            }
            0x2b | 0xcb => {
                let (args, arglist) = if op == 0x2b { (self.popn(st, m, word(insn, 0) as usize), false) } else { (vec![self.pop(st, m)], true) };
                let path = self.pop(st, m);
                // A plan, home or slot dispatcher resolves its calls by its own rules (below), so its key names it; any other proc shares.
                let own = m.guard.planned.contains(&p) || m.guard.home.contains(&p) || m.guard.slot_sites.contains_key(&p);
                let key = (if own { (p << 8) | 0x2b } else { 0x2b }, path.v, AVal::BOT);
                let (t, dynamic) = if let Some((t, d, _)) = self.dyn_targets.get(&key) {
                    (t.clone(), *d)
                } else {
                let mut t: Vec<u32> = Vec::new();
                let mut dynamic = false;
                if path.v.has(PROC) {
                    match path.v.p {
                        ANY if m.guard.planned.contains(&p) => {
                            // A plan dispatcher's slot or slot field (`PLANNED_CALL()`): the proc_slots lint proves it holds a proc the
                            // program names, so it is one of those, whatever the analysis lost on the way.
                            t.extend(m.taken_procs.iter().copied());
                        }
                        ANY => {
                            // A proc value the analysis lost (`text2path()`, an unknown field): any proc.
                            t.extend(m.all_procs.iter().copied());
                            dynamic = true;
                        }
                        ANY_TAKEN => {
                            // A proc reference (`PROC_REF`): one of the procs the program names; bounded, not dynamic.
                            t.extend(m.taken_procs.iter().copied());
                        }
                        q => t.extend(m.hier.psets.borrow().members(q)),
                    }
                }
                if path.v.has(STR) {
                    if path.v.one_text().is_some() {
                        let s = m.image.string(rustydream_image::StrId(path.v.s));
                        let s = s.strip_prefix(b"/proc/").unwrap_or(s);
                        if let Some(g) = m.global_procs.get(&crate::hier::name_key(s)) {
                            t.extend(g.iter().copied());
                        }
                    } else if let Some(pre) = m.prefix_of(path.v.s).and_then(|b| b.strip_prefix(b"/proc/")).filter(|b| !b.is_empty() && !b.contains(&b'/')).map(|b| b.to_vec()) {
                        // `call("/proc/x_[n]")`: a global proc whose name begins with the literal (`lattice::PFX`); bounded.
                        let pre = crate::hier::name_key(&pre);
                        for (name, g) in m.global_procs.iter() {
                            if name.starts_with(&pre) {
                                t.extend(g.iter().copied());
                            }
                        }
                    } else {
                        // A name that is always a literal text names a proc some literal spells: those are its targets, followed like
                        // any call's (not dynamic).
                        let literal = path.v.s == LIT && path.v.bits & !(STR | NULL) == 0;
                        for (name, g) in m.global_procs.iter() {
                            if literal && !m.literal_texts.contains(name) {
                                continue;
                            }
                            t.extend(g.iter().copied());
                        }
                        dynamic |= !literal;
                    }
                }
                if m.guard.planned.contains(&p) && (path.v.bits & OPAQUE == OPAQUE || path.v.has(STR) || (path.v.has(PROC) && matches!(path.v.p, ANY | ANY_TAKEN))) {
                    // A plan dispatcher's `PLANNED_CALL_GLOBAL(slot)`: a global proc the code takes as a value (`guard::Guard::planned`);
                    // bounded, so not dynamic even when the value arrived as text the analysis could not read.
                    t.extend(m.guard.paths.keys().copied().filter(|&q| m.procs.owner[q as usize].is_none()));
                    dynamic = false;
                } else if path.v.bits & OPAQUE == OPAQUE {
                    dynamic = true;
                }
                if m.guard.home.contains(&p) || m.guard.slot_sites.contains_key(&p) {
                    // The guard's dispatch proc, or a slot dispatcher: each call of it is modelled at its site (`guarded_call`,
                    // `slot_site_call`).
                    t.clear();
                    dynamic = false;
                }
                t.sort_unstable();
                t.dedup();
                let t: std::rc::Rc<[u32]> = t.into();
                self.dyn_targets.insert(key, (t.clone(), dynamic, false));
                (t, dynamic)
                };
                if dynamic {
                    // Tracing: the proc value and where it came from (`report::byname_sites`, `DynamicCall` rows).
                    m.note_escape(EscKind::DynamicCall, p, pc as u32, ANY, path.v);
                    m.note_escape_key(EscKind::DynamicCall, p, pc as u32, path.prov);
                }
                // A type proc named by path runs on the caller's src; a global one on null.
                let src = m.hier.join(self.read_loc(m, m.src_loc(p)), AVal::NULLV);
                let r = self.call(m, p, pc, &t, Some(src), &args, arglist, false, dynamic, queue);
                self.push(st, r);
            }
            0xb5 | 0xcc => {
                let (args, arglist) = if op == 0xb5 { (self.popn(st, m, word(insn, 0) as usize), false) } else { (vec![self.pop(st, m)], true) };
                let name = self.pop(st, m);
                let obj = self.pop(st, m);
                let own = m.guard.planned.contains(&p) || m.guard.home.contains(&p) || m.guard.slot_sites.contains_key(&p);
                let key = (if own { (p << 8) | 0xb5 } else { 0xb5 }, name.v, obj.v);
                let (t, dynamic, host) = if let Some((t, d, h)) = self.dyn_targets.get(&key) {
                    (t.clone(), *d, *h)
                } else {
                let mut t: Vec<u32> = Vec::new();
                let mut dynamic = false;
                let mut host = false;
                if name.v.has(PROC) {
                    match name.v.p {
                        ANY if m.guard.planned.contains(&p) => {
                            // A plan dispatcher's slot or slot field (`PLANNED_CALL()`): the proc_slots lint proves it holds a proc the
                            // program names, so it is one of those, whatever the analysis lost on the way.
                            t.extend(m.taken_procs.iter().copied());
                        }
                        ANY => {
                            // A proc value the analysis lost (`text2path()`, an unknown field): any proc.
                            t.extend(m.all_procs.iter().copied());
                            dynamic = true;
                        }
                        ANY_TAKEN => {
                            // A proc reference (`PROC_REF`): one of the procs the program names; bounded, not dynamic. On an object of
                            // a known class only the ones its class can run (a proc of an unrelated type is a run-time error).
                            if obj.v.has(OBJ) && obj.v.obj != ANY {
                                let c = obj.v.obj;
                                t.extend(m.taken_procs.iter().copied().filter(|&q| m.procs.owner[q as usize].is_some_and(|o| m.hier.is_sub(o, c) || m.hier.is_sub(c, o))));
                            } else {
                                t.extend(m.taken_procs.iter().copied());
                            }
                        }
                        q => {
                            // One proc, or a set of procs (`lattice::PSET`): on an object of a known class, the ones its class can run.
                            let all = m.hier.psets.borrow().members(q);
                            if all.len() > 1 && obj.v.has(OBJ) && obj.v.obj != ANY {
                                let c = obj.v.obj;
                                t.extend(all.into_iter().filter(|&q| m.procs.owner[q as usize].is_none_or(|o| m.hier.is_sub(o, c) || m.hier.is_sub(c, o))));
                            } else {
                                t.extend(all);
                            }
                        }
                    }
                }
                if m.guard.planned.contains(&p) && (name.v.has(STR) || name.v.bits & OPAQUE == OPAQUE) {
                    // A plan dispatcher's `PLANNED_CALL(x, name)`: the name a proc-ref slot proved a `PROC_REF()` literal (`guard::Guard::planned`),
                    // so one of the procs of a callable name the object's class can run; bounded, its arguments as given.
                    let callable = |q: u32| m.image.procs[q as usize].name.is_some_and(|n| m.guard.names.contains_key(&crate::hier::name_key(m.image.string(n))));
                    if obj.v.has(OBJ) && obj.v.obj != ANY {
                        let c = obj.v.obj;
                        t.extend((0..m.image.procs.len() as u32).filter(|&q| callable(q) && m.procs.owner[q as usize].is_some_and(|o| m.hier.is_sub(o, c) || m.hier.is_sub(c, o))));
                    } else {
                        t.extend(m.all_procs.iter().copied().filter(|&q| callable(q) && m.procs.owner[q as usize].is_some()));
                    }
                } else if name.v.has(STR) {
                    if name.v.one_text().is_some() {
                        let s = m.image.string(rustydream_image::StrId(name.v.s)).to_vec();
                        let mut short: &[u8] = &s;
                        for marker in [&b"/proc/"[..], &b"/verb/"[..]] {
                            if let Some(at) = s.windows(marker.len()).rposition(|w| w == marker) {
                                short = &s[at + marker.len()..];
                            }
                        }
                        let (d, h) = self.dispatch(m, obj.v, short);
                        t.extend(d);
                        host |= h;
                    } else if let Some(pre) = m.prefix_of(name.v.s).map(|b| b.to_vec()).filter(|b| !b.contains(&b'/')) {
                        // `call(D, "set_[v]")`: a proc of the object's class whose name begins with the literal (`lattice::PFX`); bounded,
                        // followed like any call's.
                        let starts = |q: u32| m.image.procs[q as usize].name.is_some_and(|n| m.image.string(n).starts_with(&pre));
                        if obj.v.has(OBJ) && obj.v.obj != ANY {
                            let c = obj.v.obj;
                            t.extend((0..m.image.procs.len() as u32).filter(|&q| starts(q) && m.procs.owner[q as usize].is_some_and(|o| m.hier.is_sub(o, c) || m.hier.is_sub(c, o))));
                        } else {
                            t.extend(m.all_procs.iter().copied().filter(|&q| starts(q)));
                        }
                    } else {
                        // Any proc of the object's class (one whose name the program spells as a literal, when the name is always a
                        // literal text).
                        let literal = name.v.s == LIT && name.v.bits & !(STR | NULL) == 0;
                        let named = |q: u32| !literal || m.image.procs[q as usize].name.is_some_and(|n| m.literal_texts.contains(m.image.string(n)));
                        if obj.v.has(OBJ) && obj.v.obj != ANY {
                            let c = obj.v.obj;
                            t.extend((0..m.image.procs.len() as u32).filter(|&q| named(q) && m.procs.owner[q as usize].is_some_and(|o| m.hier.is_sub(o, c) || m.hier.is_sub(c, o))));
                        } else {
                            t.extend(m.all_procs.iter().copied().filter(|&q| named(q)));
                        }
                        // A literal name reaches only the procs a literal spells: followed like any call. Any other text is open.
                        dynamic |= !literal;
                        host |= !literal;
                    }
                }
                if name.v.bits & OPAQUE == OPAQUE && !m.guard.planned.contains(&p) {
                    dynamic = true;
                }
                if m.guard.home.contains(&p) || m.guard.slot_sites.contains_key(&p) {
                    // The guard's dispatch proc, or a slot dispatcher: each call of it is modelled at its site (`guarded_call`,
                    // `slot_site_call`).
                    t.clear();
                    dynamic = false;
                    host = false;
                }
                t.sort_unstable();
                t.dedup();
                let t: std::rc::Rc<[u32]> = t.into();
                self.dyn_targets.insert(key, (t.clone(), dynamic, host));
                (t, dynamic, host)
                };
                if dynamic {
                    // Tracing: the name and where it came from (`report::byname_sites`, `DynamicCall` rows).
                    m.note_escape(EscKind::DynamicCall, p, pc as u32, if obj.v.has(OBJ) { obj.v.obj } else { ANY }, name.v);
                    m.note_escape_key(EscKind::DynamicCall, p, pc as u32, name.prov);
                }
                let r = self.call(m, p, pc, &t, Some(obj.v), &args, arglist, host, dynamic, queue);
                self.push(st, r);
            }
            0x01 | 0xcf => {
                let (args, arglist) = if op == 0x01 { (self.popn(st, m, word(insn, 0) as usize), false) } else { (vec![self.pop(st, m)], true) };
                let ty = self.pop(st, m);
                let mut result = AVal::BOT;
                let mut t: Vec<u32> = Vec::new();
                let new_name = b"New";
                let mut host = false;
                if ty.v.has(TYPE) {
                    let c = ty.v.ty;
                    if c & PRIM != 0 {
                        if c & 0xff == 40 {
                            let l = self.new_list(m, p, pc, 1, 0);
                            self.store_elem(m, l, SV::of(AVal::NULLV, NOPROV), false, queue);
                            result = m.hier.join(result, l);
                        } else {
                            result = m.hier.join(result, AVal::obj(ANY));
                            host = true;
                        }
                    } else {
                        // `new /list` and `new /alist` are lists, not objects.
                        let is_list = [m.cls_of("/list"), m.cls_of("/alist")].iter().any(|&l| l != ANY && c != ANY && m.hier.is_sub(c, l));
                        if is_list {
                            // `new /list(n)`: n nulls; `new /alist`.
                            let alist = m.cls_of("/alist");
                            let flags = if alist != ANY && m.hier.is_sub(c, alist) { CELL_ALIST } else { 0 };
                            let l = self.new_list(m, p, pc, 1, flags);
                            self.store_elem(m, l, SV::of(AVal::NULLV, NOPROV), false, queue);
                            result = m.hier.join(result, l);
                        } else {
                            result = m.hier.join(result, AVal::obj(c));
                            let (d, _) = self.dispatch(m, AVal::obj(c), new_name);
                            t.extend(d);
                            if c == ANY {
                                result = m.hier.join(result, AVal::LISTV);
                            }
                        }
                    }
                }
                if ty.v.bits & !(TYPE | NULL) != 0 {
                    result = m.hier.join(result, AVal::obj(ANY).with(LIST));
                    let (d, _) = self.dispatch(m, AVal::obj(ANY), new_name);
                    t.extend(d);
                    host = true;
                }
                t.sort_unstable();
                t.dedup();
                let r = self.call(m, p, pc, &t, Some(AVal { bits: result.bits & OBJ, ..result }.norm()), &args, arglist, false, false, queue);
                let _ = r;
                let _ = host;
                self.push(st, SV::of(result, NOPROV));
            }
            0x0c => {
                // `del x` runs Del() (a host hook, whose parameters are unknown anyway).
                self.pop(st, m);
            }
            0x7b => {
                let k = self.pop(st, m);
                let l = self.pop(st, m);
                let r = self.index_read(m, p, pc, l.v, k.v, queue);
                self.push(st, r);
            }
            0x7c => {
                let k = self.pop(st, m);
                let l = self.pop(st, m);
                let v = self.pop(st, m);
                // `L[k] = v` where `L` was just read as `x.vars` is an explicit by-name write.
                let code = &m.image.procs[p as usize].code;
                let outer = self.vars_chain;
                self.vars_chain |= (pc.saturating_sub(3)..pc).any(|i| matches!(code[i].operands.first(), Some(Operand::Var(r)) if code[i].opcode == 0x33 && names_vars(m, r)));
                self.index_write(m, p, pc, l.v, k, v, queue);
                self.vars_chain = outer;
            }
            0x1a | 0xc8 | 0x17c => {
                let k = word(insn, 0) as usize;
                let k = if op == 0x1a { k } else { 2 * k };
                let items = self.popn(st, m, k);
                // A named-argument package: consumed by the arglist call that follows.
                let next = m.image.procs[p as usize].code.get(pc + 1).map(|i| i.opcode).unwrap_or(0);
                let pack = op == 0xc8 && matches!(next, 0xcd | 0xcf | 0xc9 | 0xca | 0xcb | 0xcc | 0xd3 | 0x13b | 0x117 | 0x17b);
                let flags = if op == 0x17c { CELL_ALIST } else if pack { CELL_PACK } else { 0 };
                let l = self.new_list(m, p, pc, 0, flags);
                if pack {
                    let entries = items
                        .chunks(2)
                        .map(|kv| {
                            let key = match kv[0].fact {
                                Fact::Int(n) if n > 0 => PackKey::Pos(n),
                                _ => match kv[0].v.one_text() {
                                    Some(t) if kv[0].v.bits & !STR == 0 => PackKey::Name(t),
                                    _ => PackKey::Unknown,
                                },
                            };
                            (key, kv.get(1).copied().unwrap_or(SV::of(AVal::NULLV, NOPROV)))
                        })
                        .collect();
                    self.last_pack = Some((p, pc, entries));
                }
                if op == 0x1a {
                    for i in &items {
                        self.store_elem(m, l, *i, false, queue);
                    }
                } else {
                    for kv in items.chunks(2) {
                        self.store_elem(m, l, kv[0], false, queue);
                        if let Some(v) = kv.get(1) {
                            self.store_elem(m, l, *v, true, queue);
                        }
                    }
                }
                self.push(st, SV::of(l, NOPROV));
            }
            0x19 => {
                self.pop(st, m);
                let l = self.new_list(m, p, pc, 0, 0);
                self.store_elem(m, l, SV::of(AVal::NULLV, NOPROV), false, queue);
                self.push(st, SV::of(l, NOPROV));
            }
            0xd2 | 0xd0 | 0xd1 => {
                // pick(L), min(L), max(L): an item, or null for an empty list.
                let l = self.pop(st, m);
                let mut e = self.elems(m, p, pc, l.v, true, false);
                if l.v.bits & !(LIST | NULL) != 0 {
                    e.v = m.hier.join(e.v, m.opaque());
                    e.prov = m.root(Cat::HostResult, p, pc as u32);
                }
                e.v = e.v.with(NULL);
                self.push(st, e);
            }
            0x97 => {
                // `locate(T) in container`: an object (of type T for a constant type), or null.
                let c = self.pop(st, m);
                let t = self.pop(st, m);
                let _ = c;
                let cls = if t.v.bits == TYPE && t.v.ty != ANY && t.v.ty & PRIM == 0 { t.v.ty } else { ANY };
                self.push(st, SV::of(AVal::obj(cls).with(NULL), NOPROV));
            }
            0xaf => {
                self.pop(st, m);
                let o = m.opaque();
                let r = self.root_sv(m, Cat::Savefile, p, pc, o);
                self.push(st, r);
            }
            0x10a | 0x139 | 0xb8 => {
                let a = self.pop(st, m);
                self.escape(m, a.v, ListEsc::IntoUntrackedList, queue);
                // `text2path()` of a literal text that names no proc or verb branch is a type path (or null).
                let type_text = op == 0x10a
                    && a.v.bits & !STR == 0
                    && a.v.one_text().is_some_and(|t| {
                        let s = m.image.string(rustydream_image::StrId(t));
                        !s.windows(6).any(|w| w == b"/proc/" || w == b"/verb/") && !s.ends_with(b"/proc") && !s.ends_with(b"/verb")
                    });
                if op == 0x10a && !type_text {
                    let e = m.anyproc_sources.entry((p, pc as u32)).or_insert(AVal::BOT);
                    *e = m.hier.join(*e, a.v);
                }
                let v = match op {
                    0x10a if type_text => AVal { bits: TYPE | NULL, ty: ANY, ..AVal::BOT },
                    0x10a => AVal { bits: TYPE | PROC | NULL, ty: ANY, p: ANY, ..AVal::BOT },
                    0xb8 => AVal::LISTV,
                    _ => m.opaque(),
                };
                let r = self.root_sv(m, Cat::Decode, p, pc, v);
                self.push(st, r);
            }
            _ => return self.generic(m, p, pc, insn, st, queue),
        }
        true
    }

    fn read_place(&mut self, m: &mut Model, p: u32, pc: usize, var: &VarRef, st: &mut St, queue: &mut VecDeque<u32>) -> SV {
        // `place()` evaluates the chain once; the read and the write then use the same Cache value.
        let mut c = var.clone();
        while let VarRef::SetCache(a, b) = c {
            let r = self.read_var(m, p, pc, &a, st, queue);
            st.cache = r.v;
            c = *b;
        }
        self.read_var(m, p, pc, &c, st, queue)
    }

    fn write_place(&mut self, m: &mut Model, p: u32, pc: usize, var: &VarRef, v: SV, st: &mut St, queue: &mut VecDeque<u32>) {
        let mut c = var;
        while let VarRef::SetCache(_, b) = c {
            c = b;
        }
        self.write_var(m, p, pc, c, v, st, queue);
    }

    #[allow(clippy::too_many_arguments)]
    fn binary(&mut self, m: &mut Model, p: u32, pc: usize, op: u32, a: AVal, b: AVal, queue: &mut VecDeque<u32>) -> SV {
        // `arith.rs` `binary`: an object operand goes to `operator+` or the host; an icon resource to the host.
        if a.has(OBJ) || (b.has(OBJ) && !a.has(LIST | VARS)) || a.has(RES) {
            // An object runs one of its `operator` procs with the other operand (the left operand's `vars` list part
            // is not passed); the host's arithmetic otherwise, which keeps no reference.
            if a.has(OBJ) {
                self.operator_call(m, p, pc, a, b, queue);
            }
            if b.has(OBJ) && !a.has(LIST | VARS) {
                self.operator_call(m, p, pc, b, a, queue);
            }
            let o = m.opaque();
            return self.root_sv(m, Cat::Operator, p, pc, o);
        }
        let numish = |x: AVal| x.bits & (NULL | NUM) != 0;
        let mut r = 0u16;
        let a_list = a.has(LIST | VARS | GVARS);
        let mut list = AVal::BOT;
        // A new list from `a`'s items and assoc values (a bound `vars` list gives its names), with `b`'s added (`+`,
        // `|`, `^`, `&`: `&` keeps a subset of `a`'s): no reference to either list is kept.
        let mut new_from = |this: &mut Interp, m: &mut Model, a: AVal, b: Option<AVal>| -> AVal {
            let l = this.new_list(m, p, pc, 2, 0);
            if a.has(LIST) {
                this.add_into(m, p, pc, l, SV::of(AVal { bits: LIST, ..a }.norm(), NOPROV), queue);
            }
            if a.has(VARS | GVARS) {
                this.store_elem(m, l, SV::of(AVal::STRV, NOPROV), false, queue);
            }
            if let Some(b) = b {
                this.add_into(m, p, pc, l, SV::of(b.without(NULL), NOPROV), queue);
            }
            l
        };
        match op {
            0x3e => {
                if numish(a) && numish(b) {
                    r |= NUM;
                }
                if a.has(STR) && b.has(STR | NULL) {
                    r |= STR;
                }
                if a.has(NULL) && b.has(STR) {
                    r |= STR;
                }
                if a_list {
                    list = new_from(self, m, a, Some(b));
                } else if a.has(NULL) && b.has(LIST) {
                    // `null + L`: a copy of L.
                    list = new_from(self, m, AVal { bits: LIST, ..b }.norm(), None);
                }
            }
            0x3f => {
                if numish(a) && numish(b) {
                    r |= NUM;
                }
                if a_list {
                    list = new_from(self, m, a, None);
                }
            }
            0x7e | 0x7f | 0x80 => {
                if a_list {
                    list = new_from(self, m, a, if op == 0x7e { None } else { Some(b) });
                }
                if numish(a) && numish(b) {
                    r |= NUM;
                }
            }
            _ => {
                if numish(a) && numish(b) {
                    r |= NUM;
                }
            }
        }
        SV::of(m.hier.join(AVal::bits(r), list), NOPROV)
    }

    #[allow(clippy::too_many_arguments)]
    fn augment(&mut self, m: &mut Model, p: u32, pc: usize, op: u32, old: AVal, rhs: AVal, queue: &mut VecDeque<u32>) -> SV {
        // `arith.rs` `augment`: an object takes `operator+=` or the host's; a list is changed in place and stays itself.
        let mut r = AVal::BOT;
        let mut prov = NOPROV;
        if old.has(OBJ) {
            // `operator+=` (or `operator+`) runs with `rhs`.
            self.operator_call(m, p, pc, old, rhs, queue);
            r = m.hier.join(r, m.opaque());
            prov = m.root(Cat::Operator, p, pc as u32);
        }
        if old.has(LIST | VARS | GVARS) {
            // `L += x` (`|=`, `^=`) adds x to L in place (a list's items and assoc values, as `binary`); `-=`, `&=` only
            // remove. L stays itself.
            if old.has(LIST) && matches!(op, 0x45 | 0x4b | 0x4c) {
                let l = AVal { bits: LIST, ..old }.norm();
                self.add_into(m, p, pc, l, SV::of(rhs.without(NULL), NOPROV), queue);
            }
            r = m.hier.join(r, AVal { bits: old.bits & (LIST | VARS | GVARS), ..old }.norm());
        }
        let rest = old.without(OBJ | LIST | VARS | GVARS);
        if !rest.is_bot() {
            let binop = match op {
                0x45 => 0x3e,
                0x46 => 0x3f,
                0x47 => 0x40,
                0x48 => 0x41,
                0x49 | 0x177 => 0x42,
                0x4a => 0x7e,
                0x4b => 0x7f,
                0x4c => 0x80,
                0x4d => 0x82,
                _ => 0x83,
            };
            let b = self.binary(m, p, pc, binop, rest, rhs, queue);
            r = m.hier.join(r, b.v);
            if b.prov != NOPROV {
                prov = b.prov;
            }
        }
        SV::of(r, prov)
    }

    fn generic(&mut self, m: &mut Model, p: u32, pc: usize, insn: &rustydream_image::Insn, st: &mut St, queue: &mut VecDeque<u32>) -> bool {
        let op = insn.opcode;
        let Some(row) = ops::lookup(op) else {
            *m.unhandled.entry(format!("{op:#x}")).or_default() += 1;
            return true;
        };
        let count = |c: Count| -> Option<usize> {
            Some(match c {
                Count::N(k) => k as usize,
                Count::Op(i) => word(insn, i as usize) as usize,
                Count::OpPlus(i, k) => word(insn, i as usize) as usize + k as usize,
                Count::Twice(i) => 2 * word(insn, i as usize) as usize,
                Count::CallArgs(i) => {
                    let w = word(insn, i as usize);
                    if w == 0xffff { 1 } else { w as usize }
                }
                Count::Special => return None,
            })
        };
        let (Some(pops), Some(pushes)) = (count(row.pops), count(row.pushes)) else {
            *m.unhandled.entry(row.name.to_string()).or_default() += 1;
            return true;
        };
        let args = self.popn(st, m, pops);
        if may_retain(row) {
            for a in &args {
                self.escape(m, a.v, ListEsc::NativeCall, queue);
            }
        }
        // A variable operand this rule does not model: the operation may change it (`icon.Turn()` on the icon var).
        if let Some(Operand::Var(v)) = insn.operands.iter().find(|o| matches!(o, Operand::Var(_))) {
            let v = v.clone();
            let o = m.opaque();
            let r = self.root_sv(m, Cat::HostResult, p, pc, o);
            self.read_place(m, p, pc, &v, st, queue);
            self.write_place(m, p, pc, &v, r, st, queue);
        }
        if matches!(row.flow, ops::Flow::Call) {
            *m.unhandled.entry(row.name.to_string()).or_default() += 1;
        }
        for _ in 0..pushes {
            let r = match self.result_kind[op as usize] {
                Some(bits) if bits & LIST != 0 => {
                    // A new list with what the host puts in it.
                    let atom = m.cls_of("/atom");
                    let turf = m.cls_of("/turf");
                    let seed = match row.name {
                        "View" | "OView" | "Range" | "ORange" | "Viewers" | "OViewers" | "Hearers" | "OHearers" => AVal::obj(atom),
                        "Block" | "BlockCoordinates" => AVal::obj(turf),
                        // `typesof(/datum/proc)` lists procs (the store check found it), so a path or a proc.
                        "TypesOf" => {
                            let mut k = AVal::BOT;
                            for a in &args {
                                k = m.hier.join(k, a.v);
                            }
                            // Type paths list types. A literal text naming a proc or verb branch lists procs the program counts as
                            // taken (`hier::typesof_literal_prefixes`). Any other text may name any proc branch.
                            let branch = |a: &SV| {
                                a.v.bits & !STR == 0
                                    && a.v.one_text().is_some_and(|t| {
                                        let s = m.image.string(rustydream_image::StrId(t));
                                        s.ends_with(b"/proc") || s.ends_with(b"/verb")
                                    })
                            };
                            if k.bits & !(TYPE | NULL) == 0 {
                                AVal::ty(ANY)
                            } else if args.iter().all(|a| a.v.bits & !(TYPE | NULL) == 0 || branch(a)) {
                                m.hier.join(AVal::ty(ANY), AVal::proc(ANY_TAKEN))
                            } else {
                                let e = m.anyproc_sources.entry((p, pc as u32)).or_insert(AVal::BOT);
                                *e = m.hier.join(*e, k);
                                m.hier.join(AVal::ty(ANY), AVal::proc(ANY))
                            }
                        }
                        "SplitText" | "SplitTextChar" | "IconStates" | "FList" => AVal::STRV,
                        "EmptyList" => AVal::NULLV,
                        _ => m.opaque(),
                    };
                    let l = self.new_list(m, p, pc, 3, 0);
                    self.store_elem(m, l, SV::of(seed, NOPROV), false, queue);
                    SV::of(m.hier.join(AVal::bits(bits & !LIST), l), NOPROV)
                }
                Some(bits) => SV::of(AVal::bits(bits), NOPROV),
                None => {
                    let mut o = m.opaque();
                    // An operation with no rule of its own may return a list it was passed (`pick()`-like).
                    for a in &args {
                        if a.v.has(LIST) {
                            o = m.hier.join(o, AVal::list(a.v.lst));
                        }
                    }
                    self.root_sv(m, Cat::HostResult, p, pc, o)
                }
            };
            self.push(st, r);
        }
        match row.flow {
            ops::Flow::Return | ops::Flow::Throw => false,
            _ => true,
        }
    }
}

fn join_state(m: &Model, old: &mut St, new: St) -> bool {
    let mut grew = false;
    let h = &m.hier;
    if old.stack.len() != new.stack.len() {
        // Should not happen in compiled code; keep the shorter stack's depth (reported by the caller's mismatch count).
        let k = old.stack.len().min(new.stack.len());
        if old.stack.len() > k {
            old.stack.truncate(k);
            grew = true;
        }
    }
    for (a, b) in old.stack.iter_mut().zip(new.stack.iter()) {
        if h.join_into(&mut a.v, b.v) {
            grew = true;
        }
        if a.fact != b.fact && a.fact != Fact::None {
            a.fact = Fact::None;
            grew = true;
        }
        if a.prov == NOPROV && b.prov != NOPROV {
            a.prov = b.prov;
        }
    }
    let regs = [(&mut old.cache, new.cache), (&mut old.key, new.key), (&mut old.dot, new.dot), (&mut old.iter, new.iter), (&mut old.iterv, new.iterv), (&mut old.eval, new.eval)];
    for (a, b) in regs {
        if h.join_into(a, b) {
            grew = true;
        }
    }
    for (a, b) in [(&mut old.locals, &new.locals), (&mut old.args, &new.args)] {
        if a.len() < b.len() {
            a.resize(b.len(), AVal::NULLV);
            grew = true;
        }
        for (x, y) in a.iter_mut().zip(b.iter()) {
            if h.join_into(x, *y) {
                grew = true;
            }
        }
    }
    for (a, b) in [(&mut old.cache_saved, &new.cache_saved), (&mut old.key_saved, &new.key_saved), (&mut old.iter_saved, &new.iter_saved), (&mut old.iterv_saved, &new.iterv_saved)] {
        if a.len() > b.len() {
            a.truncate(b.len());
            grew = true;
        }
        for (x, y) in a.iter_mut().zip(b.iter()) {
            if h.join_into(x, *y) {
                grew = true;
            }
        }
    }
    if old.flag != new.flag && old.flag != Fact::None {
        old.flag = Fact::None;
        grew = true;
    }
    grew
}
