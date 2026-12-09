//! The program's static structure the analysis reads: the type tree (ancestry in O(1), nearest common ancestors), the
//! declared variables grouped into fields, and procs grouped by the names a call can reach them by.

use std::collections::HashMap;

use rustydream_image::{Const, ProcId, ProcOwner, ProgramImage, StrId};

use crate::lattice::{ANY, ANY_TAKEN, PRIM};

pub struct Hier {
    pub parent: Vec<Option<u32>>,
    pub depth: Vec<u32>,
    pre: Vec<u32>,
    last: Vec<u32>,
    /// Type by path text.
    pub by_path: HashMap<Vec<u8>, u32>,
    /// The list cells (`lattice::Cells`): joins of list values union their sets.
    pub cells: std::cell::RefCell<crate::lattice::Cells>,
    /// The sets of procs a proc value can be (`lattice::PSET`): joins of two proc values union them.
    pub psets: std::cell::RefCell<crate::lattice::ProcSets>,
}

impl Hier {
    pub fn new(image: &ProgramImage) -> Hier {
        let n = image.types.len();
        let parent: Vec<Option<u32>> = image.types.iter().map(|t| t.parent.map(|p| p.0)).collect();
        let mut children: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut roots = Vec::new();
        for (i, p) in parent.iter().enumerate() {
            match p {
                Some(p) if (*p as usize) < n && *p as usize != i => children[*p as usize].push(i as u32),
                _ => roots.push(i as u32),
            }
        }
        let mut pre = vec![u32::MAX; n];
        let mut last = vec![0; n];
        let mut depth = vec![0; n];
        let mut counter = 0u32;
        for r in roots {
            // Iterative pre-order walk: (type, next child index).
            let mut stack = vec![(r, 0usize)];
            pre[r as usize] = counter;
            counter += 1;
            while let Some(&mut (t, ref mut i)) = stack.last_mut() {
                if *i < children[t as usize].len() {
                    let c = children[t as usize][*i];
                    *i += 1;
                    if pre[c as usize] != u32::MAX {
                        continue;
                    }
                    pre[c as usize] = counter;
                    counter += 1;
                    depth[c as usize] = depth[t as usize] + 1;
                    stack.push((c, 0));
                } else {
                    last[t as usize] = counter - 1;
                    stack.pop();
                }
            }
        }
        let by_path = image.types.iter().enumerate().map(|(i, t)| (image.string(t.path).to_vec(), i as u32)).collect();
        Hier { parent, depth, pre, last, by_path, cells: std::cell::RefCell::new(crate::lattice::Cells::new(true)), psets: Default::default() }
    }

    /// `a` is `b` or a subtype of it. `ANY` is an ancestor of everything; nothing but `ANY` is under `ANY`.
    pub fn is_sub(&self, a: u32, b: u32) -> bool {
        if b == ANY {
            return true;
        }
        if a == ANY || a & PRIM != 0 || b & PRIM != 0 {
            return a == b;
        }
        let (pa, pb) = (self.pre[a as usize], self.pre[b as usize]);
        pa >= pb && pa <= self.last[b as usize]
    }

    pub fn nca(&self, a: u32, b: u32) -> u32 {
        if a == b {
            return a;
        }
        if a == ANY || b == ANY || a == ANY_TAKEN || b == ANY_TAKEN || a & PRIM != 0 || b & PRIM != 0 {
            return ANY;
        }
        let (mut a, mut b) = (a, b);
        while self.depth[a as usize] > self.depth[b as usize] {
            match self.parent[a as usize] {
                Some(p) => a = p,
                None => return ANY,
            }
        }
        while self.depth[b as usize] > self.depth[a as usize] {
            match self.parent[b as usize] {
                Some(p) => b = p,
                None => return ANY,
            }
        }
        while a != b {
            match (self.parent[a as usize], self.parent[b as usize]) {
                (Some(x), Some(y)) => {
                    a = x;
                    b = y;
                }
                _ => return ANY,
            }
        }
        a
    }

    /// `a` narrowed to `b` (both upper bounds of one object's class): the deeper when one is under the other, else `b`.
    pub fn meet(&self, a: u32, b: u32) -> u32 {
        if self.is_sub(a, b) { a } else { b }
    }

    pub fn chain(&self, t: u32) -> impl Iterator<Item = u32> + '_ {
        let mut cur = Some(t);
        let mut guard = 0;
        std::iter::from_fn(move || {
            let c = cur?;
            guard += 1;
            if guard > 10_000 {
                return None;
            }
            cur = self.parent[c as usize];
            Some(c)
        })
    }
}

/// A field: every declaration of one variable name on one root type and its subtypes (a subtype's redeclaration joins
/// its ancestor's field).
#[derive(Clone, Debug)]
pub struct Field {
    pub root: u32,
    pub name: StrId,
    /// `var/global` (the field is a global slot, `Vm::static_slot`).
    pub is_static: bool,
    pub flags: u32,
    /// Every type that declares or sets a default for it, with the constant.
    pub defaults: Vec<(u32, Const)>,
}

pub struct Fields {
    pub fields: Vec<Field>,
    /// (type, name) to the field a read on that type reaches through its chain.
    resolved: std::cell::RefCell<HashMap<(u32, u32), Option<u32>>>,
    /// Name to every field of that name.
    pub by_name: HashMap<u32, Vec<u32>>,
    /// Type to the fields declared on it.
    pub declared_on: Vec<Vec<u32>>,
}

impl Fields {
    pub fn new(image: &ProgramImage, hier: &Hier) -> Fields {
        let n = image.types.len();
        // Declarations by (type, name).
        let mut decl: HashMap<(u32, u32), (u32, Const)> = HashMap::new();
        for (t, def) in image.types.iter().enumerate() {
            for d in &def.var_decls {
                decl.entry((t as u32, d.name.0)).or_insert((d.flags, d.default));
            }
        }
        let mut fields: Vec<Field> = Vec::new();
        let mut of: HashMap<(u32, u32), u32> = HashMap::new();
        let mut declared_on = vec![Vec::new(); n];
        // Types by depth, so an ancestor's field exists before a subtype redeclares it.
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.sort_by_key(|&t| hier.depth[t as usize]);
        for &t in &order {
            for d in &image.types[t as usize].var_decls {
                let key = (t, d.name.0);
                if of.contains_key(&key) {
                    continue;
                }
                let up = hier.chain(t).skip(1).find_map(|a| of.get(&(a, d.name.0)).copied());
                let f = match up {
                    Some(f) => f,
                    None => {
                        let (flags, _) = decl[&key];
                        fields.push(Field { root: t, name: d.name, is_static: flags & 1 != 0, flags, defaults: Vec::new() });
                        declared_on[t as usize].push(fields.len() as u32 - 1);
                        fields.len() as u32 - 1
                    }
                };
                fields[f as usize].defaults.push((t, d.default));
                of.insert(key, f);
            }
        }
        let mut by_name: HashMap<u32, Vec<u32>> = HashMap::new();
        for (i, f) in fields.iter().enumerate() {
            by_name.entry(f.name.0).or_default().push(i as u32);
        }
        let mut me = Fields { fields, resolved: Default::default(), by_name, declared_on };
        // Overrides (`x = 3` on a subtype) are initial values of the field they reach.
        for (t, def) in image.types.iter().enumerate() {
            for (name, c) in &def.var_defaults {
                if let Some(f) = me.resolve(hier, t as u32, name.0) {
                    me.fields[f as usize].defaults.push((t as u32, *c));
                }
            }
        }
        me
    }

    /// The field `name` on type `t`'s chain, if one declares it.
    pub fn resolve(&self, hier: &Hier, t: u32, name: u32) -> Option<u32> {
        if let Some(hit) = self.resolved.borrow().get(&(t, name)) {
            return *hit;
        }
        let found = self.by_name.get(&name).and_then(|fs| {
            // The deepest field root on the chain.
            fs.iter().copied().filter(|&f| hier.is_sub(t, self.fields[f as usize].root)).max_by_key(|&f| hier.depth[self.fields[f as usize].root as usize])
        });
        self.resolved.borrow_mut().insert((t, name), found);
        found
    }

    /// The fields named `name` declared below `t` (reached when the object is a subtype that declares it).
    pub fn below(&self, hier: &Hier, t: u32, name: u32) -> Vec<u32> {
        self.by_name
            .get(&name)
            .map(|fs| fs.iter().copied().filter(|&f| { let r = self.fields[f as usize].root; r != t && hier.is_sub(r, t) }).collect())
            .unwrap_or_default()
    }
}

/// Procs grouped by the key a call by name reaches them through: the display name with spaces as underscores, and the
/// last segment of the path (`Vm::find_proc` looks for both spellings and falls back to the path's tail).
pub struct Procs {
    pub key_of: Vec<Vec<u32>>,
    pub by_key: HashMap<Vec<u8>, Vec<u32>>,
    /// Procs whose path appears as a constant (`Const::Proc`) somewhere: what a proc value can name.
    pub taken: Vec<bool>,
    pub owner: Vec<Option<u32>>,
    /// `targets` answers by (class, name key).
    pub cache: std::cell::RefCell<HashMap<(u32, Vec<u8>), std::rc::Rc<[u32]>>>,
}

/// The proc path prefixes `typesof()` lists through literal texts naming a proc or verb branch (`"/mob/proc"` -> `/mob/`): any proc
/// whose path starts with the type's path and continues into a `proc` or `verb` branch. A superset (subtypes' procs included).
pub fn typesof_literal_prefixes(image: &ProgramImage) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for d in &image.procs {
        for (at, insn) in d.code.iter().enumerate() {
            if insn.opcode != 0xa7 {
                continue;
            }
            let n = match insn.operands.first() {
                Some(rustydream_image::Operand::Word(w)) => *w as usize,
                _ => continue,
            };
            for k in 1..=n.min(at) {
                let prev = &d.code[at - k];
                if prev.opcode != 0x60 {
                    continue;
                }
                if let Some(rustydream_image::Operand::Value(v)) = prev.operands.first() {
                    if let Const::Str(s) = &v.constant {
                        let t = image.string(*s);
                        for branch in [&b"/proc"[..], &b"/verb"[..]] {
                            if let Some(ty) = t.strip_suffix(branch) {
                                let mut pre = ty.to_vec();
                                pre.push(b'/');
                                if !out.contains(&pre) {
                                    out.push(pre);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn name_key(text: &[u8]) -> Vec<u8> {
    text.iter().map(|&c| if c == b' ' { b'_' } else { c }).collect()
}

impl Procs {
    pub fn new(image: &ProgramImage) -> Procs {
        let mut keys: HashMap<Vec<u8>, u32> = HashMap::new();
        let mut by_key: HashMap<Vec<u8>, Vec<u32>> = HashMap::new();
        let mut key_of = Vec::with_capacity(image.procs.len());
        let mut owner = Vec::with_capacity(image.procs.len());
        for (i, d) in image.procs.iter().enumerate() {
            let mut ks = Vec::new();
            if let Some(n) = d.name {
                ks.push(name_key(image.string(n)));
            }
            if let Some(p) = d.path {
                let path = image.string(p);
                let tail = path.rsplit(|&c| c == b'/').next().unwrap_or(path);
                let k = name_key(tail);
                if !ks.contains(&k) {
                    ks.push(k);
                }
            }
            let mut ids = Vec::new();
            for k in ks {
                let next = keys.len() as u32;
                let id = *keys.entry(k.clone()).or_insert(next);
                by_key.entry(k).or_default().push(i as u32);
                ids.push(id);
            }
            key_of.push(ids);
            owner.push(match d.owner {
                ProcOwner::Type(t) => Some(t.0),
                _ => None,
            });
        }
        let mut taken = vec![false; image.procs.len()];
        let mut mark = |c: &Const| {
            if let Const::Proc(p) = c {
                taken[p.index()] = true;
            }
        };
        for d in &image.procs {
            for p in &d.params {
                mark(&p.default);
            }
            for insn in &d.code {
                for o in &insn.operands {
                    match o {
                        rustydream_image::Operand::Value(v) => mark(&v.constant),
                        rustydream_image::Operand::Switch { cases, .. } => cases.iter().for_each(|(v, _)| mark(&v.constant)),
                        _ => {}
                    }
                }
            }
        }
        for t in &image.types {
            t.var_defaults.iter().for_each(|(_, c)| mark(c));
            t.var_decls.iter().for_each(|d| mark(&d.default));
        }
        for g in &image.globals {
            mark(&g.default);
        }
        // A verb is a proc value the host hands out (`verbs` lists, a client's commands) without a constant naming it.
        for (i, d) in image.procs.iter().enumerate() {
            if d.is_verb {
                taken[i] = true;
            }
        }
        // `typesof("/mob/proc", "/mob/verb")` with literal texts lists the procs (or verbs) of that type and its subtypes: they are
        // proc values too (`typesof_literal_procs`).
        let lit = typesof_literal_prefixes(image);
        if !lit.is_empty() {
            for (i, d) in image.procs.iter().enumerate() {
                if let Some(p) = d.path {
                    let path = image.string(p);
                    if lit.iter().any(|pre| path.starts_with(pre)) {
                        taken[i] = true;
                    }
                }
            }
        }
        Procs { key_of, by_key, taken, owner, cache: Default::default() }
    }

    /// Every proc a call of `name` can reach on an object of class `c` (`ANY`: any object): the definition `find_proc`
    /// finds on the chain and every definition below `c`.
    pub fn targets(&self, image: &ProgramImage, hier: &Hier, c: u32, name: &[u8]) -> std::rc::Rc<[u32]> {
        let c = if c & PRIM != 0 { ANY } else { c };
        let key = name_key(name);
        if let Some(hit) = self.cache.borrow().get(&(c, key.clone())) {
            return hit.clone();
        }
        let out: std::rc::Rc<[u32]> = self.targets_uncached(image, hier, c, &key).into();
        self.cache.borrow_mut().insert((c, key), out.clone());
        out
    }

    fn targets_uncached(&self, image: &ProgramImage, hier: &Hier, c: u32, key: &[u8]) -> Vec<u32> {
        let Some(cands) = self.by_key.get(key) else { return Vec::new() };
        if c == ANY {
            return cands.clone();
        }
        let cand_set: std::collections::HashSet<u32> = cands.iter().copied().collect();
        let mut out = Vec::new();
        // The chain's own definition: the first type on the chain listing one (its first listed definition).
        'chain: for t in hier.chain(c) {
            for p in &image.types[t as usize].procs {
                if cand_set.contains(&p.0) && !image.procs[p.index()].is_verb {
                    out.push(p.0);
                    break 'chain;
                }
            }
        }
        // A verb or a proc the chain lists only under its verbs.
        if out.is_empty() {
            'v: for t in hier.chain(c) {
                for p in &image.types[t as usize].verbs {
                    if cand_set.contains(&p.0) {
                        out.push(p.0);
                        break 'v;
                    }
                }
            }
        }
        for &p in cands {
            if let Some(o) = self.owner[p as usize] {
                if o != c && hier.is_sub(o, c) && out.first() != Some(&p) {
                    out.push(p);
                }
            }
        }
        out
    }
}

pub fn proc_label(image: &ProgramImage, p: ProcId) -> String {
    image.procs[p.index()].path.map(|s| image.text(s)).unwrap_or_else(|| format!("<proc {}>", p.0))
}

pub fn type_label(image: &ProgramImage, t: u32) -> String {
    if t == ANY {
        "any".into()
    } else if t as usize >= image.types.len() {
        format!("<type {t}>")
    } else {
        image.text(image.types[t as usize].path)
    }
}

