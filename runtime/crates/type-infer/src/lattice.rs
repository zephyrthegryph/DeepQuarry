//! The value lattice: a set of value kinds, with the class of an object (nearest common ancestor on join), the type a
//! type-path value names, the object a bound `vars` list belongs to, and one constant text or proc when only one is
//! possible. `runtime/docs/type_inference.md` section 2.

use std::collections::HashMap;

use crate::hier::Hier;

pub const NULL: u16 = 1;
pub const NUM: u16 = 2;
pub const STR: u16 = 4;
/// An object (datum, atom, client, world, image, matrix, icon, ...): `obj` is its class.
pub const OBJ: u16 = 8;
/// A list or alist (not bound to an object): `lst` names the set of list cells it can be (section 2a).
pub const LIST: u16 = 16;
/// A type path value (`/obj/x`, or a primitive path `/list`): `ty` names it.
pub const TYPE: u16 = 32;
/// A proc path value: `p` names it.
pub const PROC: u16 = 64;
/// A cache resource (icon, sound, file).
pub const RES: u16 = 128;
/// A map-style instance prototype (`/obj/x{name = "y"}` as a value).
pub const INST: u16 = 256;
/// `initial()` of a default built at creation (`Value::Hidden`).
pub const HIDDEN: u16 = 512;
/// An object's `vars` list: `vars` is the object's class. A store into it writes the object's variable by name.
pub const VARS: u16 = 1024;
/// The global `vars` list: a store into it writes a global by name.
pub const GVARS: u16 = 2048;

pub const ALL: u16 = 4095;
/// Everything a value from a source the analysis does not follow can be, except the two bound `vars` lists, which only
/// a `vars` read makes (the analysis follows where they go; `Model::escaped`).
pub const OPAQUE: u16 = ALL & !(VARS | GVARS);

/// A class or a symbol: `ANY` is "any", anything else an image index.
pub const ANY: u32 = u32::MAX;
/// A proc value of any proc whose path appears as a constant in the program (`Const::Proc`).
pub const ANY_TAKEN: u32 = u32::MAX - 1;
/// In `AVal::s`: the text is one of the program's literal texts (two different literals joined), not a computed one.
pub const LIT: u32 = u32::MAX - 1;
/// A type id for a primitive path (`/list`, `/savefile`, ...): the tag in the low byte.
pub const PRIM: u32 = 0x8000_0000;

/// The list cell of every list the analysis does not follow (a host result, a decoded list, a list that escaped): its
/// elements are unknown and a value stored into it escapes. Cell 0; the set `{TOP}` is set id 0 (`LISTV`).
pub const TOP_CELL: u32 = 0;
pub const TOP_SET: u32 = 0;
/// A set of more list cells than this is merged into one cell (the members are unified, `Cells::union`).
pub const SET_CAP: usize = 8;

/// Cell flags (meaningful on a cell that is its own representative).
/// An alist: a number key is a key, not an index.
pub const CELL_ALIST: u8 = 1;
/// A host list (`contents`, `overlays`, ...): its elements are what the host keeps there (seeded), and a value stored into
/// it is copied or converted by the host (it escapes).
pub const CELL_PINNED: u8 = 2;
/// A proc's `args` list: its items are the proc's arguments, and a store into it writes them.
pub const CELL_ARGS: u8 = 4;
/// A named-argument package (`f(a, b = 1)` compiled to an assoc list for an arglist call): only its assoc values are arguments.
pub const CELL_PACK: u8 = 8;

/// The list cells (section 2a): a union-find over allocation sites, and the interned sets of cells a list value can be.
/// Joining two list values unions their sets; a set larger than `SET_CAP` unifies its members. The model applies each
/// union to the cells' element locations (`Model::flush_cells`).
pub struct Cells {
    pub parent: Vec<u32>,
    pub flags: Vec<u8>,
    pub sets: Vec<Vec<u32>>,
    pub set_ids: HashMap<Vec<u32>, u32>,
    /// Unions not yet applied to the model: (absorbed cell, representative).
    pub pending: Vec<(u32, u32)>,
    /// Flags a representative gained (the model applies what they mean to its elements).
    pub flagged: Vec<(u32, u8)>,
    /// Off: every list value is `{TOP}` (the run without element tracking).
    pub on: bool,
    /// Bumped by every union: the memo below holds only for one generation.
    pub generation: u32,
    /// `join_sets` results: (a, b) with a < b -> (generation, result).
    join_memo: HashMap<(u32, u32), (u32, u32)>,
    /// The one-cell set of each representative (`u32::MAX`: not interned yet).
    single_ids: Vec<u32>,
}

impl Cells {
    pub fn new(on: bool) -> Cells {
        let mut c = Cells { parent: vec![TOP_CELL], flags: vec![0], sets: Vec::new(), set_ids: HashMap::new(), pending: Vec::new(), flagged: Vec::new(), on, generation: 0, join_memo: HashMap::new(), single_ids: Vec::new() };
        let id = c.intern(vec![TOP_CELL]);
        debug_assert_eq!(id, TOP_SET);
        c
    }
    pub fn find(&mut self, mut x: u32) -> u32 {
        let mut root = x;
        while self.parent[root as usize] != root {
            root = self.parent[root as usize];
        }
        while self.parent[x as usize] != root {
            let next = self.parent[x as usize];
            self.parent[x as usize] = root;
            x = next;
        }
        root
    }
    pub fn new_cell(&mut self, flags: u8) -> u32 {
        let c = self.parent.len() as u32;
        self.parent.push(c);
        self.flags.push(flags);
        c
    }
    pub fn intern(&mut self, set: Vec<u32>) -> u32 {
        if let Some(&id) = self.set_ids.get(&set) {
            return id;
        }
        let id = self.sets.len() as u32;
        self.sets.push(set.clone());
        self.set_ids.insert(set, id);
        id
    }
    pub fn single(&mut self, c: u32) -> u32 {
        let r = self.find(c);
        if let Some(&id) = self.single_ids.get(r as usize) {
            if id != u32::MAX {
                return id;
            }
        }
        let id = self.intern(vec![r]);
        if self.single_ids.len() <= r as usize {
            self.single_ids.resize(r as usize + 1, u32::MAX);
        }
        self.single_ids[r as usize] = id;
        id
    }
    /// Unify two cells; the representative is the top cell when either is, else the lower id.
    pub fn union(&mut self, a: u32, b: u32) -> u32 {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return ra;
        }
        let (rep, other) = if ra == TOP_CELL || (rb != TOP_CELL && ra < rb) { (ra, rb) } else { (rb, ra) };
        self.parent[other as usize] = rep;
        self.generation += 1;
        let gained = self.flags[other as usize] & !self.flags[rep as usize];
        self.flags[rep as usize] |= self.flags[other as usize];
        if gained != 0 {
            self.flagged.push((rep, gained));
        }
        self.pending.push((other, rep));
        rep
    }
    pub fn add_flags(&mut self, c: u32, f: u8) {
        let r = self.find(c);
        let gained = f & !self.flags[r as usize];
        if gained != 0 {
            self.flags[r as usize] |= gained;
            self.flagged.push((r, gained));
        }
    }
    pub fn flags_of(&mut self, c: u32) -> u8 {
        let r = self.find(c);
        self.flags[r as usize]
    }
    /// The representatives of a set's members (deduplicated, sorted).
    pub fn members(&mut self, set: u32) -> Vec<u32> {
        if set == ANY {
            return vec![TOP_CELL];
        }
        let raw = self.sets[set as usize].clone();
        let mut out: Vec<u32> = raw.into_iter().map(|c| self.find(c)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
    pub fn join_sets(&mut self, a: u32, b: u32) -> u32 {
        if a == b {
            return a;
        }
        if a == ANY {
            return b;
        }
        if b == ANY {
            return a;
        }
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(&(g, r)) = self.join_memo.get(&key) {
            if g == self.generation {
                return r;
            }
        }
        let mut m = self.members(a);
        m.extend(self.members(b));
        let r = self.canon(m);
        self.join_memo.insert(key, (self.generation, r));
        r
    }
    /// A set from cell ids: representatives, deduplicated; past `SET_CAP` the non-top members are unified.
    pub fn canon(&mut self, m: Vec<u32>) -> u32 {
        let mut m: Vec<u32> = m.into_iter().map(|c| self.find(c)).collect();
        m.sort_unstable();
        m.dedup();
        let top = m.first() == Some(&TOP_CELL);
        let rest: Vec<u32> = m.iter().copied().filter(|&c| c != TOP_CELL).collect();
        if rest.len() > SET_CAP {
            let mut rep = rest[0];
            for &c in &rest[1..] {
                rep = self.union(rep, c);
            }
            let rep = self.find(rep);
            m = if top && rep != TOP_CELL { vec![TOP_CELL, rep] } else { vec![rep] };
        }
        self.intern(m)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AVal {
    pub bits: u16,
    /// With `LIST`: the set of list cells (`Cells::sets` id) the list can be.
    pub lst: u32,
    pub obj: u32,
    pub ty: u32,
    pub vars: u32,
    /// The one text this can be (a `StrId`), or `ANY`.
    pub s: u32,
    /// The one proc this can be, `ANY_TAKEN`, or `ANY` (any proc at all: `text2path`).
    pub p: u32,
}

impl Default for AVal {
    fn default() -> Self {
        AVal::BOT
    }
}

impl AVal {
    pub const BOT: AVal = AVal { bits: 0, lst: ANY, obj: ANY, ty: ANY, vars: ANY, s: ANY, p: ANY };
    pub const NULLV: AVal = AVal { bits: NULL, ..AVal::BOT };
    pub const NUMV: AVal = AVal { bits: NUM, ..AVal::BOT };
    pub const STRV: AVal = AVal { bits: STR, ..AVal::BOT };
    /// A list the analysis does not follow.
    pub const LISTV: AVal = AVal { bits: LIST, lst: TOP_SET, ..AVal::BOT };
    pub const OPAQUEV: AVal = AVal { bits: OPAQUE, lst: TOP_SET, ..AVal::BOT };

    pub fn bits(bits: u16) -> AVal {
        AVal { bits, ..AVal::BOT }
    }
    /// A list of the cells of set `set`.
    pub fn list(set: u32) -> AVal {
        AVal { bits: LIST, lst: set, ..AVal::BOT }
    }
    pub fn obj(c: u32) -> AVal {
        AVal { bits: OBJ, obj: c, ..AVal::BOT }
    }
    pub fn ty(t: u32) -> AVal {
        AVal { bits: TYPE, ty: t, ..AVal::BOT }
    }
    pub fn text(s: u32) -> AVal {
        AVal { bits: STR, s, ..AVal::BOT }
    }
    pub fn proc(p: u32) -> AVal {
        AVal { bits: PROC, p, ..AVal::BOT }
    }
    pub fn vars(c: u32) -> AVal {
        AVal { bits: VARS, vars: c, ..AVal::BOT }
    }
    /// The one literal text this can be, if any.
    pub fn one_text(&self) -> Option<u32> {
        (self.has(STR) && self.s != ANY && self.s != LIT).then_some(self.s)
    }
    pub fn has(&self, b: u16) -> bool {
        self.bits & b != 0
    }
    pub fn is_bot(&self) -> bool {
        self.bits == 0
    }
    /// Canonical form: a field whose bit is clear reads `ANY`, so equal sets compare equal.
    pub fn norm(mut self) -> AVal {
        if !self.has(OBJ) {
            self.obj = ANY;
        }
        if !self.has(TYPE) {
            self.ty = ANY;
        }
        if !self.has(VARS) {
            self.vars = ANY;
        }
        if !self.has(STR) {
            self.s = ANY;
        }
        if !self.has(PROC) {
            self.p = ANY;
        }
        if !self.has(LIST) {
            self.lst = ANY;
        } else if self.lst == ANY {
            self.lst = TOP_SET;
        }
        self
    }
    pub fn with(mut self, b: u16) -> AVal {
        self.bits |= b;
        self
    }
    pub fn without(mut self, b: u16) -> AVal {
        self.bits &= !b;
        self.norm()
    }
}

fn join_sym(a: u32, b: u32) -> u32 {
    if a == b {
        a
    } else if a == ANY || b == ANY {
        ANY
    } else {
        ANY_TAKEN
    }
}

fn join_text(a: u32, b: u32) -> u32 {
    if a == b {
        a
    } else if a == ANY || b == ANY {
        ANY
    } else {
        LIT
    }
}

impl Hier {
    pub fn join(&self, a: AVal, b: AVal) -> AVal {
        if a.bits == 0 {
            return b;
        }
        if b.bits == 0 {
            return a;
        }
        let mut r = AVal { bits: a.bits | b.bits, ..AVal::BOT };
        r.obj = match (a.has(OBJ), b.has(OBJ)) {
            (true, true) => self.nca(a.obj, b.obj),
            (true, false) => a.obj,
            (false, true) => b.obj,
            _ => ANY,
        };
        r.ty = match (a.has(TYPE), b.has(TYPE)) {
            (true, true) => self.nca(a.ty, b.ty),
            (true, false) => a.ty,
            (false, true) => b.ty,
            _ => ANY,
        };
        r.vars = match (a.has(VARS), b.has(VARS)) {
            (true, true) => self.nca(a.vars, b.vars),
            (true, false) => a.vars,
            (false, true) => b.vars,
            _ => ANY,
        };
        r.s = match (a.has(STR), b.has(STR)) {
            (true, true) => join_text(a.s, b.s),
            (true, false) => a.s,
            (false, true) => b.s,
            _ => ANY,
        };
        r.p = match (a.has(PROC), b.has(PROC)) {
            (true, true) => join_sym(a.p, b.p),
            (true, false) => a.p,
            (false, true) => b.p,
            _ => ANY,
        };
        r.lst = match (a.has(LIST), b.has(LIST)) {
            (true, true) => self.cells.borrow_mut().join_sets(a.lst, b.lst),
            (true, false) => a.lst,
            (false, true) => b.lst,
            _ => ANY,
        };
        r
    }

    /// `a` joined into `*into`; true when it grew.
    pub fn join_into(&self, into: &mut AVal, a: AVal) -> bool {
        let j = self.join(*into, a);
        if j != *into {
            *into = j;
            true
        } else {
            false
        }
    }

    /// Is every value of `a` a value of `b` (the instrumented check and the tests use this; `b` is the inferred set).
    pub fn leq(&self, a: AVal, b: AVal) -> bool {
        self.join(a, b) == b
    }

    /// The text a set prints as: `num|null`, `obj(/obj/item)`, ...
    pub fn show(&self, v: AVal, image: &rustydream_image::ProgramImage) -> String {
        if v.bits == 0 {
            return "never".into();
        }
        if v.bits & OPAQUE == OPAQUE && v.obj == ANY && v.ty == ANY {
            return if v.has(VARS) { "unknown+vars".into() } else { "unknown".into() };
        }
        let mut parts = Vec::new();
        let cls = |c: u32| -> String {
            if c == ANY {
                "any".into()
            } else if c & PRIM != 0 && c != ANY && c != ANY_TAKEN {
                format!("prim{}", c & 0xff)
            } else {
                image.text(image.types[c as usize].path)
            }
        };
        for (b, n) in [(NUM, "num"), (STR, "text"), (RES, "resource"), (INST, "instance"), (HIDDEN, "hidden"), (GVARS, "global.vars")] {
            if v.has(b) {
                if b == STR && v.s == LIT {
                    parts.push("text(literal)".into());
                } else if b == STR && v.s != ANY {
                    parts.push(format!("text({:?})", image.text(rustydream_image::StrId(v.s))));
                } else {
                    parts.push(n.to_string());
                }
            }
        }
        if v.has(LIST) {
            let m = self.cells.borrow_mut().members(v.lst);
            parts.push(match (m.as_slice(), m.contains(&TOP_CELL)) {
                ([TOP_CELL], _) => "list".into(),
                (_, true) => format!("list({} cells+untracked)", m.len() - 1),
                ([c], false) => format!("list(cell {c})"),
                _ => format!("list({} cells)", m.len()),
            });
        }
        if v.has(OBJ) {
            parts.push(format!("obj({})", cls(v.obj)));
        }
        if v.has(TYPE) {
            parts.push(format!("path({})", cls(v.ty)));
        }
        if v.has(PROC) {
            parts.push(match v.p {
                ANY => "proc(any)".into(),
                ANY_TAKEN => "proc(taken)".into(),
                p => format!("proc({})", image.procs[p as usize].path.map(|s| image.text(s)).unwrap_or_default()),
            });
        }
        if v.has(VARS) {
            parts.push(format!("vars({})", cls(v.vars)));
        }
        if v.has(NULL) {
            parts.push("null".into());
        }
        parts.join("|")
    }
}
