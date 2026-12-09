//! Stage 1: the type tree resolved from the image.
//!
//! Per type: the parent chain, the effective variable table (every declared and
//! builtin variable with the default the type's chain gives it), and the procs
//! the type itself lists (looked up by name up the chain).

use std::collections::HashMap;

use crate::{Const, ProcDef, ProcId, ProgramImage, StrId, TypeDef, TypeId};

use super::names::{Builtin, Names};

/// One type with everything resolved.
#[derive(Debug, Default)]
pub struct TypeInfo {
    pub parent: Option<TypeId>,
    /// Parent count to the root (the root is 0).
    pub depth: u32,
    /// Effective instance variables sorted by name id: declared (not `global`)
    /// and builtin variables with the default the chain assigns. A `Hidden`
    /// default is built by the type's initializer proc at instance creation.
    pub vars: Box<[(StrId, Const)]>,
    /// The storage slot of each entry of `vars` (parallel to it). Layouts are prefix-compatible: a child keeps every slot of its
    /// parent and appends its own new variables (in name order), so a variable has one slot in the whole subtree of the type
    /// that first has it ([`TypeTable::field_guard`]). An object's storage is indexed by slot, not by `vars` position.
    pub slots: Box<[u32]>,
    /// Position in `vars` of the variable each slot holds (the inverse of `slots`).
    pub layout: Box<[u32]>,
    /// Depth-first preorder number of the type: `t` descends from `a` exactly when `a.pre <= t.pre <= a.last`.
    pub pre: u32,
    /// The largest preorder number in the type's subtree.
    pub last: u32,
    /// Procs and verbs this type lists, sorted by name id. A name can be
    /// listed twice (a proc and a verb of one name); the proc comes first.
    pub procs: Box<[(StrId, ProcId)]>,
    /// Variables this type declares with the `global` flag (shared storage).
    pub static_decls: Vec<StrId>,
    /// The type has a mob record.
    pub is_mob: bool,
}

/// A plain stored variable of a type ([`TypeTable::stored_field`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredField {
    /// Preorder range of the types that store the name at `slot`.
    pub lo: u32,
    pub hi: u32,
    pub slot: u32,
    /// A write is a plain store (no side effect in the host).
    pub plain_write: bool,
}

/// Problems found while resolving.
#[derive(Debug, Default)]
pub struct TypeReport {
    pub types: usize,
    pub roots: usize,
    pub max_depth: u32,
    pub bad_parents: Vec<TypeId>,
    pub cycles: Vec<TypeId>,
    pub total_var_entries: usize,
    /// Types whose slot layout has a slot no variable fills (a parent variable missing from a child: never expected).
    pub layout_holes: usize,
    /// Types reached by the preorder walk (every type when the tree has no cycle).
    pub preorder_numbered: usize,
    pub total_own_procs: usize,
    pub hidden_defaults: usize,
    pub types_with_initializer: usize,
    pub static_decls: usize,
    pub unnamed_procs: usize,
}

pub struct TypeTable {
    pub types: Vec<TypeInfo>,
    by_path: HashMap<Vec<u8>, TypeId>,
    global_procs: Vec<(StrId, ProcId)>,
    pub report: TypeReport,
}

fn builtin_entries(t: &TypeDef, b: &Builtin) -> Vec<(StrId, Const)> {
    let num = |v: f32| Const::Number(v.to_bits());
    let mut out: Vec<(StrId, Const)> = Vec::with_capacity(24);
    if let Some(s) = t.name { out.push((b.name, Const::Str(s))); }
    if let Some(s) = t.desc { out.push((b.desc, Const::Str(s))); }
    if let Some(r) = t.icon { out.push((b.icon, Const::Resource(r))); }
    if let Some(s) = t.icon_state { out.push((b.icon_state, Const::Str(s))); }
    if let Some(s) = t.text { out.push((b.text, Const::Str(s))); }
    if let Some(s) = t.maptext { out.push((b.maptext, Const::Str(s))); }
    if let Some(s) = t.suffix { out.push((b.suffix, Const::Str(s))); }
    out.push((b.dir, num(f32::from(t.dir))));
    let f = t.flags;
    out.push((b.opacity, num((f & 0x1) as f32)));
    out.push((b.density, num(((f >> 1) & 1) as f32)));
    out.push((b.luminosity, num(((f >> 3) & 7) as f32)));
    out.push((b.gender, num(((f >> 6) & 3) as f32)));
    out.push((b.mouse_drop_zone, num(((f >> 8) & 1) as f32)));
    out.push((b.mouse_opacity, num(((((f >> 12) & 3) + 1) & 3) as f32)));
    let anim = if f & 0x400 != 0 { 0 } else { (((f >> 14) & 3) + 1) & 3 };
    out.push((b.animate_movement, num(anim as f32)));
    out.push((b.appearance_flags, num((f >> 21) as f32)));
    out.push((b.layer, Const::Number(t.layer_bits)));
    // The class record holds `[width, height, x, y]` (x and y signed), each 0 when the type does not set it: the value is then
    // the parent's, down to BYOND's 32, 32, 0, 0 (`names::BUILTIN_DEFAULTS`; host corpus `census_atom_builtin_defaults2`).
    let [mw, mh, mx, my] = t.maptext_geometry;
    for (k, v) in [(b.maptext_width, f32::from(mw)), (b.maptext_height, f32::from(mh)), (b.maptext_x, f32::from(mx as i16)), (b.maptext_y, f32::from(my as i16))] {
        if v != 0.0 {
            out.push((k, num(v)));
        }
    }
    if let Some(m) = &t.mob {
        if let Some(k) = m.key { out.push((b.key, Const::Str(k))); }
        out.push((b.sight, num(f32::from(m.sight & 0x7f))));
        if let Some((mask, dark, invis)) = m.extended_sight {
            out.push((b.sight, num(mask as f32)));
            out.push((b.see_in_dark, num(f32::from(dark))));
            out.push((b.see_invisible, num(f32::from(invis))));
        }
    }
    out
}

impl TypeTable {
    pub fn build(image: &ProgramImage, names: &Names) -> Self {
        let n = image.types.len();
        let mut report = TypeReport { types: n, ..TypeReport::default() };

        // Depth by walking parents (iteratively, with cycle detection).
        let mut depth: Vec<Option<u32>> = vec![None; n];
        for start in 0..n {
            if depth[start].is_some() {
                continue;
            }
            let mut chain = vec![start];
            let mut cur = start;
            let base: Option<u32>;
            loop {
                match image.types[cur].parent {
                    None => { base = Some(0); break; }
                    Some(p) if p.index() >= n => {
                        report.bad_parents.push(TypeId(cur as u32));
                        base = Some(0);
                        break;
                    }
                    Some(p) => {
                        if let Some(d) = depth[p.index()] { base = Some(d + 1); break; }
                        if chain.contains(&p.index()) {
                            report.cycles.push(TypeId(cur as u32));
                            base = Some(0);
                            break;
                        }
                        chain.push(p.index());
                        cur = p.index();
                    }
                }
            }
            let mut d = base.unwrap_or(0);
            // `chain` ends at the type whose depth is `d` (root-most reached).
            for &c in chain.iter().rev() {
                depth[c] = Some(d);
                d += 1;
            }
        }

        // Which types carry the atom builtins: `/atom` or `/image` or a type under one of them. Walk the whole ancestry: `/atom`
        // itself has `/datum` as its parent in the image, so the root-most ancestor is `/datum` for every type (taking the root
        // made no type atom-like, and every atom read null for `name`, `icon_state`, `density`, `opacity`, ...).
        let atom_like: Vec<bool> = (0..n)
            .map(|mut i| {
                for _ in 0..64 {
                    let path = image.string(image.types[i].path);
                    if path == b"/atom" || path == b"/image" {
                        return true;
                    }
                    match image.types[i].parent {
                        Some(p) if p.index() < n => i = p.index(),
                        _ => return false,
                    }
                }
                false
            })
            .collect();

        // `/atom/movable` and `/mob` below an atom: the scopes of [`super::names::BUILTIN_DEFAULTS`].
        let under = |root: &[u8]| -> Vec<bool> {
            (0..n)
                .map(|mut i| {
                    for _ in 0..64 {
                        if image.string(image.types[i].path) == root {
                            return true;
                        }
                        match image.types[i].parent {
                            Some(p) if p.index() < n => i = p.index(),
                            _ => return false,
                        }
                    }
                    false
                })
                .collect()
        };
        let movable_like = under(b"/atom/movable");
        let mob_like = under(b"/mob");

        // Resolve in depth order so a parent is ready before its children.
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| depth[i].unwrap_or(0));
        let mut infos: Vec<TypeInfo> = (0..n).map(|_| TypeInfo::default()).collect();
        for &i in &order {
            let t = &image.types[i];
            let parent_ok = t.parent.filter(|p| p.index() < n && depth[p.index()] < depth[i]);
            let mut table: Vec<(StrId, Const)> = match parent_ok {
                Some(p) => infos[p.index()].vars.to_vec(),
                None => Vec::new(),
            };
            let set = |table: &mut Vec<(StrId, Const)>, k: StrId, v: Const| {
                match table.binary_search_by_key(&k, |e| e.0) {
                    Ok(at) => table[at].1 = v,
                    Err(at) => table.insert(at, (k, v)),
                }
            };
            // BYOND's own defaults first (at the root of each scope: a child inherits them from its parent's table), so a
            // declaration or compiled override below replaces them.
            if atom_like[i] && parent_ok.is_none_or(|p| !atom_like[p.index()] || movable_like[i] != movable_like[p.index()] || mob_like[i] != mob_like[p.index()]) {
                for (k, scope, v) in &names.defaults {
                    let applies = match scope {
                        super::names::Scope::Atom => true,
                        super::names::Scope::Movable => movable_like[i],
                        super::names::Scope::Mob => mob_like[i],
                    };
                    if applies && table.binary_search_by_key(k, |e| e.0).is_err() {
                        set(&mut table, *k, *v);
                    }
                }
            }
            let mut statics = Vec::new();
            for d in &t.var_decls {
                if d.flags & 1 != 0 {
                    statics.push(d.name);
                    continue;
                }
                set(&mut table, d.name, d.default);
            }
            // The dedicated builtin fields are meaningful for atoms (and images);
            // for a datum the record only holds a name derived from the path.
            if atom_like[i] {
                for (k, v) in builtin_entries(t, &names.builtin) {
                    set(&mut table, k, v);
                }
            }
            for (k, v) in &t.builtin_overrides {
                set(&mut table, *k, *v);
            }
            for (k, v) in &t.var_defaults {
                set(&mut table, *k, *v);
            }
            report.total_var_entries += table.len();
            report.hidden_defaults += table.iter().filter(|e| matches!(e.1, Const::Hidden(_))).count();
            if t.initializer.is_some() {
                report.types_with_initializer += 1;
            }
            report.static_decls += statics.len();
            let mut procs: Vec<(StrId, ProcId)> = Vec::with_capacity(t.procs.len() + t.verbs.len());
            for list in [&t.procs, &t.verbs] {
                for &p in list.iter() {
                    match image.procs.get(p.index()).and_then(|d| d.name) {
                        Some(name) => procs.push((name, p)),
                        None => report.unnamed_procs += 1,
                    }
                }
            }
            procs.sort_by_key(|e| e.0); // stable: procs before verbs for one name
            report.total_own_procs += procs.len();
            // Slots: the parent's layout first, then this type's new variables in name order (the table is a superset of the
            // parent's: it starts as a copy and only gains or overrides entries).
            let mut slots = vec![u32::MAX; table.len()];
            let mut next = 0u32;
            if let Some(p) = parent_ok {
                let pi = &infos[p.index()];
                next = pi.layout.len() as u32;
                for (k, (name, _)) in pi.vars.iter().enumerate() {
                    if let Ok(at) = table.binary_search_by_key(name, |e| e.0) {
                        slots[at] = pi.slots[k];
                    }
                }
            }
            for s in slots.iter_mut() {
                if *s == u32::MAX {
                    *s = next;
                    next += 1;
                }
            }
            let mut layout = vec![u32::MAX; next as usize];
            for (k, s) in slots.iter().enumerate() {
                layout[*s as usize] = k as u32;
            }
            if layout.contains(&u32::MAX) {
                report.layout_holes += 1;
            }
            infos[i] = TypeInfo {
                parent: parent_ok,
                depth: depth[i].unwrap_or(0),
                vars: table.into_boxed_slice(),
                slots: slots.into_boxed_slice(),
                layout: layout.into_boxed_slice(),
                pre: 0,
                last: 0,
                procs: procs.into_boxed_slice(),
                static_decls: statics,
                is_mob: t.mob.is_some(),
            };
            report.max_depth = report.max_depth.max(depth[i].unwrap_or(0));
            if t.parent.is_none() {
                report.roots += 1;
            }
        }

        // Depth-first preorder over the parent tree (roots and children in index order): a subtree is one range of numbers.
        let mut children: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut roots = Vec::new();
        for (i, info) in infos.iter().enumerate() {
            match info.parent {
                Some(p) => children[p.index()].push(i as u32),
                None => roots.push(i as u32),
            }
        }
        let mut counter = 0u32;
        let mut stack: Vec<(u32, bool)> = roots.iter().rev().map(|&r| (r, false)).collect();
        while let Some((t, done)) = stack.pop() {
            if done {
                infos[t as usize].last = counter - 1;
                continue;
            }
            infos[t as usize].pre = counter;
            counter += 1;
            stack.push((t, true));
            for &c in children[t as usize].iter().rev() {
                stack.push((c, false));
            }
        }
        report.preorder_numbered = counter as usize;

        let mut by_path = HashMap::with_capacity(n);
        for (i, t) in image.types.iter().enumerate() {
            by_path.entry(image.string(t.path).to_vec()).or_insert(TypeId(i as u32));
        }
        let mut global_procs: Vec<(StrId, ProcId)> = image
            .world
            .global_procs
            .iter()
            .filter_map(|&p| image.procs.get(p.index()).and_then(|d| d.name.map(|n| (n, p))))
            .collect();
        global_procs.sort_by_key(|e| e.0);
        Self { types: infos, by_path, global_procs, report }
    }

    pub fn by_path(&self, path: &str) -> Option<TypeId> {
        self.by_path.get(path.as_bytes()).copied()
    }

    pub fn info(&self, t: TypeId) -> &TypeInfo {
        &self.types[t.index()]
    }

    /// The type's effective default of variable `name`, if the type has it.
    pub fn var_default(&self, t: TypeId, name: StrId) -> Option<&Const> {
        let vars = &self.types[t.index()].vars;
        vars.binary_search_by_key(&name, |e| e.0).ok().map(|i| &vars[i].1)
    }

    /// The storage slot of `name` on instances of `t`.
    #[inline]
    pub fn slot_of(&self, t: TypeId, name: StrId) -> Option<usize> {
        let info = &self.types[t.index()];
        info.vars.binary_search_by_key(&name, |e| e.0).ok().map(|i| info.slots[i] as usize)
    }

    /// For `name` on `t`: its slot and the preorder range in which every type stores it at that slot (the subtree of the
    /// highest ancestor of `t` that has the variable).
    pub fn field_guard(&self, t: TypeId, name: StrId) -> Option<(u32, u32, usize)> {
        let slot = self.slot_of(t, name)?;
        let mut decl = t;
        while let Some(p) = self.types[decl.index()].parent {
            if self.slot_of(p, name) != Some(slot) {
                break;
            }
            decl = p;
        }
        let d = &self.types[decl.index()];
        Some((d.pre, d.last, slot))
    }

    /// `name` on objects of `ty` when it is a plain stored variable: its slot, the preorder range over which every type stores
    /// it there ([`TypeTable::field_guard`]) and whether a write is a plain store. `None` for what the host computes or keeps
    /// elsewhere: `visibility` on an atom (a view of `invisibility`), and any name `ty` does not have. The host's field cache
    /// (bworld `field_slot`, for a real object) and the generator's direct field sites (aot-5) both use this one rule.
    pub fn stored_field(&self, names: &Names, ty: TypeId, name: StrId) -> Option<StoredField> {
        let b = &names.builtin;
        if name == b.visibility && self.by_path("/atom").is_some_and(|a| self.is_a(ty, a)) {
            return None;
        }
        let (lo, hi, slot) = self.field_guard(ty, name)?;
        // These writes do more than store: the tag registry, the sight cache, the look copy, an /icon kept as a cache
        // resource (bworld `set_var`; a human's `icon = icon(template, "blank")` reached the preview flattener as an /icon
        // datum: looks_change_regenerates_preview).
        let plain_write = name != b.tag && name != b.opacity && name != b.luminosity && name != b.color && name != b.icon && names.image.string(name) != b"appearance";
        Some(StoredField { lo, hi, slot: slot as u32, plain_write })
    }

    /// `child` is `ancestor` or descends from it.
    pub fn is_a(&self, child: TypeId, ancestor: TypeId) -> bool {
        let (c, a) = (&self.types[child.index()], &self.types[ancestor.index()]);
        a.pre <= c.pre && c.pre <= a.last
    }

    /// First proc named `name` on `t` or its ancestors (the proc a call on an
    /// instance of `t` runs). Returns the proc and the type that lists it.
    pub fn find_proc(&self, t: TypeId, name: StrId) -> Option<(ProcId, TypeId)> {
        let mut cur = Some(t);
        while let Some(ty) = cur {
            let procs = &self.types[ty.index()].procs;
            if let Ok(at) = procs.binary_search_by_key(&name, |e| e.0) {
                let first = procs[..=at].partition_point(|e| e.0 < name);
                return Some((procs[first].1, ty));
            }
            cur = self.types[ty.index()].parent;
        }
        None
    }

    pub fn find_global_proc(&self, name: StrId) -> Option<ProcId> {
        let at = self.global_procs.binary_search_by_key(&name, |e| e.0).ok()?;
        let first = self.global_procs[..=at].partition_point(|e| e.0 < name);
        Some(self.global_procs[first].1)
    }
}

/// Name of a proc for diagnostics: its path, else its name, else its index.
pub fn proc_label(image: &ProgramImage, p: ProcId) -> String {
    let d: &ProcDef = &image.procs[p.index()];
    match (d.path, d.name) {
        (Some(path), _) => image.text(path),
        (None, Some(n)) => image.text(n),
        _ => format!("<generated proc {}>", p.0),
    }
}
