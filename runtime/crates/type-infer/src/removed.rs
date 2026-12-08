//! `Mode::Removed` (`runtime/docs/type_inference.md` section 6a): what the analysis proves if the game had no writes by
//! a run-time variable name. Two parts:
//!
//! - The entries: every call of an entry constructor (`owns_one(nameof(x), /T)`, `param(nameof(x))`, `STAT(T, x)`, ...)
//!   read out of the image with a small symbolic stack (named-argument packs included), giving the fields each entry kind
//!   names on its type, and the literal type an object entry declares.
//! - The site classes: each by-name site (a `vars[name]` store or read with a computed name) is an engine site of one
//!   entry group (it becomes direct reads and writes of the fields that group's entries name), a bounded site (the
//!   literal-named fields of its receiver's class), or a dropped one (decoders, admin tools, copies of the same variable
//!   of the same type, test code), whose writes the proposed game changes take away.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use rustydream_bvm::ops::{self, Count};
use rustydream_image::{Const, Operand, ProcOwner, StrId};

use crate::lattice::ANY;
use crate::model::Model;

/// Entry constructors whose first argument names a field of the holder (`nameof(x)`), by the group that writes them.
pub const RELATION_KINDS: &[&str] = &["owns_one", "owns_many", "ref_one", "ref_many", "gas_store", "gas_port", "proto", "shared", "links", "holder_var", "slot"];

/// One entry: the type whose block declares it (`ANY` for an entry built outside a `CAPABILITIES` block), the field name,
/// the constructor, and the type an object entry gives.
#[derive(Clone, Debug)]
pub struct Entry {
    pub owner: u32,
    pub name: u32,
    pub kind: String,
    pub ty: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteClass {
    /// An engine site of entry group `kinds` (`*`: any entry kind).
    Engine(Vec<&'static str>),
    /// The literal-named fields of the receiver's class (`class`: a fixed receiver class the site always writes).
    Bounded(Option<&'static str>),
    /// The literal-named fields declared on strict subtypes of the class (a site whose code refuses the class's own and
    /// inherited variables: `ask_sequence`'s `sequence_var()` guard).
    BoundedSubtypes(&'static str),
    /// Gone under the proposed game changes; the reason says which.
    Dropped(&'static str),
}

pub struct Removed {
    pub entries: Vec<Entry>,
    /// Field locations named by entries, by entry kind.
    pub by_kind: HashMap<String, Vec<u32>>,
    pub all_entry_locs: Vec<u32>,
    /// The literal type an entry gives its field (the nearest common ancestor when several entries name one field).
    pub entry_type: HashMap<u32, u32>,
    pub site_class: RefCell<HashMap<u32, SiteClass>>,
    targets: RefCell<HashMap<Vec<&'static str>, std::rc::Rc<[u32]>>>,
}

#[derive(Clone, Debug)]
enum Sym {
    Str(u32),
    Num(u32),
    Type(u32),
    Pack(Vec<(Sym, Sym)>),
    Other,
}

fn count(c: Count, insn: &rustydream_image::Insn) -> Option<usize> {
    let word = |i: u8| match insn.operands.get(i as usize) {
        Some(Operand::Word(w)) => *w,
        _ => 0,
    };
    Some(match c {
        Count::N(k) => k as usize,
        Count::Op(i) => word(i) as usize,
        Count::OpPlus(i, k) => word(i) as usize + k as usize,
        Count::Twice(i) => 2 * word(i) as usize,
        Count::CallArgs(i) => {
            let w = word(i);
            if w == 0xffff { 1 } else { w as usize }
        }
        Count::Special => return None,
    })
}

impl Removed {
    pub fn build(m: &Model) -> Removed {
        let image = m.image;
        let mut entries: Vec<Entry> = Vec::new();
        let kinds_outside: HashSet<&str> = RELATION_KINDS
            .iter()
            .copied()
            .chain(["param", "preset", "per_type", "rolls", "derives", "variants", "look_from", "profile", "adjacency", "edible", "needle", "set_global", "drawn_from", "toggles", "wears"])
            .collect();
        for d in image.procs.iter() {
            let name = d.name.map(|n| image.string(n)).unwrap_or_default();
            let owner = match d.owner {
                ProcOwner::Type(t) => Some(t.0),
                _ => None,
            };
            // `STAT(T, x, rule)` compiles to `T/proc/__stat_x()`.
            if let (Some(t), Some(stat)) = (owner, name.strip_prefix(b"__stat_")) {
                if let Some(&n) = m.name_texts.get(stat) {
                    entries.push(Entry { owner: t, name: n, kind: "STAT".into(), ty: None });
                }
                continue;
            }
            let block = owner.filter(|_| name.starts_with(b"__capabilities"));
            let mut stack: Vec<Sym> = Vec::new();
            let pop = |stack: &mut Vec<Sym>, k: usize| -> Vec<Sym> {
                let at = stack.len().saturating_sub(k);
                let mut v = stack.split_off(at);
                while v.len() < k {
                    v.insert(0, Sym::Other);
                }
                v
            };
            for insn in &d.code {
                match insn.opcode {
                    0x60 => stack.push(match insn.operands.first() {
                        Some(Operand::Value(v)) => match v.constant {
                            Const::Str(s) => Sym::Str(s.0),
                            Const::Type { ty, .. } => Sym::Type(ty.0),
                            Const::Number(n) => Sym::Num(n),
                            _ => Sym::Other,
                        },
                        _ => Sym::Other,
                    }),
                    0x50 => stack.push(Sym::Num(match insn.operands.first() {
                        Some(Operand::Word(w)) => *w,
                        _ => 0,
                    })),
                    0xc8 => {
                        let n = count(Count::Twice(0), insn).unwrap_or(0);
                        let flat = pop(&mut stack, n);
                        let pairs = flat.chunks(2).map(|c| (c[0].clone(), c.get(1).cloned().unwrap_or(Sym::Other))).collect();
                        stack.push(Sym::Pack(pairs));
                    }
                    0x30 | 0xcd => {
                        let q = insn.operands.iter().find_map(|o| if let Operand::Proc(q) = o { Some(q.0) } else { None });
                        let (pos, named): (Vec<Sym>, Vec<(u32, Sym)>) = if insn.opcode == 0x30 {
                            let argc = match insn.operands.first() {
                                Some(Operand::Word(w)) => *w as usize,
                                _ => 0,
                            };
                            (pop(&mut stack, argc), Vec::new())
                        } else {
                            match pop(&mut stack, 1).pop() {
                                Some(Sym::Pack(pairs)) => {
                                    let mut pos: Vec<(u32, Sym)> = Vec::new();
                                    let mut named = Vec::new();
                                    for (k, v) in pairs {
                                        match k {
                                            Sym::Num(i) => pos.push((i, v)),
                                            Sym::Str(s) => named.push((s, v)),
                                            _ => {}
                                        }
                                    }
                                    pos.sort_by_key(|x| x.0);
                                    (pos.into_iter().map(|x| x.1).collect(), named)
                                }
                                _ => (Vec::new(), Vec::new()),
                            }
                        };
                        stack.push(Sym::Other);
                        let Some(q) = q else { continue };
                        let kind = image.procs[q as usize].name.map(|n| image.text(n)).unwrap_or_default();
                        let named_ty = named.iter().find_map(|(k, v)| match (image.string(StrId(*k)), v) {
                            (b"type" | b"starts", Sym::Type(t)) => Some(*t),
                            _ => None,
                        });
                        let ty = match pos.get(1) {
                            Some(Sym::Type(t)) => Some(*t),
                            _ => named_ty,
                        };
                        let first = match pos.first() {
                            Some(Sym::Str(s)) => Some(*s),
                            _ => None,
                        };
                        match block {
                            Some(t) => {
                                // Inside a type's block: every text argument that names a field of the type is an entry's field.
                                let mut texts: Vec<(u32, bool)> = Vec::new();
                                for (i, a) in pos.iter().enumerate() {
                                    if let Sym::Str(s) = a {
                                        texts.push((*s, i == 0));
                                    }
                                }
                                for (_, a) in &named {
                                    if let Sym::Str(s) = a {
                                        texts.push((*s, false));
                                    }
                                }
                                for (s, is_first) in texts {
                                    if m.fields.resolve(&m.hier, t, s).is_some() || !m.fields.below(&m.hier, t, s).is_empty() {
                                        entries.push(Entry { owner: t, name: s, kind: kind.clone(), ty: if is_first { ty } else { None } });
                                    }
                                }
                            }
                            None => {
                                if let Some(s) = first.filter(|_| kinds_outside.contains(kind.as_str())) {
                                    entries.push(Entry { owner: ANY, name: s, kind: kind.clone(), ty });
                                }
                            }
                        }
                    }
                    op => {
                        let Some(row) = ops::lookup(op) else {
                            stack.clear();
                            continue;
                        };
                        match (count(row.pops, insn), count(row.pushes, insn)) {
                            (Some(a), Some(b)) => {
                                pop(&mut stack, a);
                                for _ in 0..b {
                                    stack.push(Sym::Other);
                                }
                            }
                            _ => stack.clear(),
                        }
                        if !matches!(row.flow, ops::Flow::Fall | ops::Flow::Call) {
                            stack.clear();
                        }
                    }
                }
            }
        }
        let mut by_kind: HashMap<String, Vec<u32>> = HashMap::new();
        let mut entry_type: HashMap<u32, u32> = HashMap::new();
        let mut all: Vec<u32> = Vec::new();
        for e in &entries {
            let locs = m.field_locs(e.owner, e.name);
            for &l in locs.iter() {
                if !matches!(m.locs[l as usize], crate::model::Loc::Field(_)) {
                    continue;
                }
                by_kind.entry(e.kind.clone()).or_default().push(l);
                all.push(l);
                if let Some(t) = e.ty {
                    let cur = entry_type.get(&l).copied();
                    entry_type.insert(l, match cur {
                        Some(c) => m.hier.nca(c, t),
                        None => t,
                    });
                }
            }
        }
        for v in by_kind.values_mut() {
            v.sort_unstable();
            v.dedup();
        }
        all.sort_unstable();
        all.dedup();
        entry_type.retain(|_, t| *t != ANY);
        Removed { entries, by_kind, all_entry_locs: all, entry_type, site_class: RefCell::new(HashMap::new()), targets: RefCell::new(HashMap::new()) }
    }

    /// The class of the by-name site in proc `p`.
    pub fn class_of(&self, m: &Model, p: u32) -> SiteClass {
        if let Some(c) = self.site_class.borrow().get(&p) {
            return c.clone();
        }
        let d = &m.image.procs[p as usize];
        let path = crate::hier::proc_label(m.image, rustydream_image::ProcId(p));
        let file = d.source.map(|s| m.image.text(s.file)).unwrap_or_default();
        let c = classify(&path, &file);
        self.site_class.borrow_mut().insert(p, c.clone());
        c
    }

    /// The field locations an engine group's entries name.
    pub fn group_locs(&self, kinds: &[&'static str]) -> std::rc::Rc<[u32]> {
        if let Some(t) = self.targets.borrow().get(kinds) {
            return t.clone();
        }
        let mut out: Vec<u32> = Vec::new();
        if kinds.contains(&"*") {
            out.extend(self.all_entry_locs.iter().copied());
        } else {
            for k in kinds {
                if let Some(v) = self.by_kind.get(*k) {
                    out.extend(v.iter().copied());
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        let rc: std::rc::Rc<[u32]> = out.into();
        self.targets.borrow_mut().insert(kinds.to_vec(), rc.clone());
        rc
    }
}

/// The site classes (section 6a lists them with the game change each one assumes).
pub fn classify(path: &str, file: &str) -> SiteClass {
    let name = path.rsplit('/').next().unwrap_or("");
    if path == "/sound/proc/operator:=" {
        return SiteClass::Dropped("copy of the same variable of an object of the same type");
    }
    if file.starts_with("code/tests/") {
        return SiteClass::Dropped("test code");
    }
    if file.contains("/admin/") || file.contains("/debugging/") || file.ends_with("prompts/reruns.dm") || file.ends_with("client/preferences.dm") {
        return SiteClass::Dropped("admin or player edit: through a typed writer of the named field");
    }
    if file.ends_with("state/serializer.dm") || file.ends_with("state/codecs.dm") || file.ends_with("io/db.dm") || file.ends_with("maps/preloader.dm") {
        return SiteClass::Dropped("decoder: writes back what was encoded from the same variable");
    }
    if file.ends_with("species/species.dm")
        || file.ends_with("dna/dna2.dm")
        || file.ends_with("dna/dna_modifier.dm")
        || file.ends_with("resleeving/infocore_records.dm")
        || file.ends_with("tools/artifact_harvester.dm")
        || file.ends_with("eating/belly_shared_lists.dm")
        || (file.ends_with("content/mob/mob.dm") && name == "item_restore_user_vars")
    {
        return SiteClass::Dropped("copy of the same variable of an object of the same type");
    }
    let group: Option<Vec<&'static str>> = match name {
        "_own_set" | "_own_add" | "_own_put" | "_rel_attach" | "_rel_map_put" | "weak_set" | "weak_add" | "rel_view_set" | "rel_forward_state" | "keyed_set_id" | "list_state_set"
        | "list_state_writable" | "shared_set" | "proto_set" | "proto_private" | "proto_replace" | "own_apply_starts_set" | "atmos_air_assign" => Some(RELATION_KINDS.to_vec()),
        "stat_store" | "stat_recompute" | "vars_write" => Some(vec!["STAT"]),
        "param_write" | "params_preinit" => Some(vec!["param"]),
        "preset_one" => Some(vec!["preset"]),
        "roll_one" => Some(vec!["rolls"]),
        "per_type_bind" => Some(vec!["per_type"]),
        "derives_compute" | "derived_recompute" => Some(vec!["derives"]),
        "variant_apply" => Some(vec!["variants"]),
        "profiles_build" | "record_write" => Some(vec!["profile"]),
        "adjacency_write" => Some(vec!["adjacency"]),
        "on_holder_preinit" if file.ends_with("look_from.dm") => Some(vec!["look_from"]),
        "bitten" if file.ends_with("edible.dm") => Some(vec!["edible"]),
        "mode_set" | "needle_inject_finish" if file.ends_with("needle.dm") => Some(vec!["needle"]),
        _ => None,
    };
    if let Some(g) = group {
        return SiteClass::Engine(g);
    }
    match name {
        "cap_build" => SiteClass::Bounded(Some("/datum/capability")),
        "put" if file.ends_with("prompts/sequence.dm") => SiteClass::BoundedSubtypes("/datum/ask_sequence"),
        "lifeform_plan_build" => SiteClass::Bounded(Some("/datum/lifeform_plan")),
        _ => SiteClass::Bounded(None),
    }
}
