//! The typed-locations sidecar read beside the image (`doc/rewrite/proposals/typed_fields.md` section 7b, decision 7). The build's
//! store rule (`analyze sem typed-locations`, tools/analyze/src/sem/field_census/typed_locations.rs) writes only the declared types it
//! proved: every value a location can hold is of the declared kind or null. This reads those rows, finds each one's location in the
//! image, and compares it with what the analysis infers. A proven row and an inferred kind that share no value is a bug in one of the
//! two (the free cross-check); a proven row narrower than the inferred kind is what the seed gains. `seed` caps each row's location
//! before the solve (`Model::caps`, `type-infer --typed`), so the solve starts from the proof; `--typed-check` solves unseeded and
//! only compares.
//!
//! Rows (tab-separated; `#` lines are comments): `F <declaring type> <var> <kind>`, `G <name> <kind>`,
//! `L <owner type> <proc> <ordinal> <local> <kind>`, `A <owner type> <proc> <ordinal> <parameter> <kind>`, `R <owner type> <proc> <ordinal>
//! <kind>`, and the element rows of proven typed lists (each element is the type or null): `E F <declaring type> <var> <element type>`,
//! `E G <name> <element type>`, `E L <owner type> <proc> <ordinal> <local> <element type>`, `E A <owner type> <proc> <ordinal> <parameter> <element type>`. `kind`: `num`, `text`, `path`, a type
//! path, or several joined by `|`. The ordinal is the definition's place among the owner's procs of that name in image order (`/` owns the
//! global procs).

use std::collections::HashMap;
use std::fmt::Write as _;

use rustydream_image::ProcOwner;

use crate::lattice::*;
use crate::model::{Cap, Model};

/// The proven rows, keyed by symbols.
#[derive(Default, Debug)]
pub struct Typed {
    pub fields: Vec<((String, String), String)>,
    pub globals: Vec<(String, String)>,
    pub locals: Vec<((String, String, u32, String), String)>,
    /// Parameters every call that can reach them gives a proven value (`ParamStatic` in the sidecar's writer).
    pub params: Vec<((String, String, u32, String), String)>,
    pub returns: Vec<((String, String, u32), String)>,
    /// List locations whose elements are proven (read, not yet seeded): the location (as in its F/G/L row) and the element type.
    pub elements: Vec<(ElemRow, String)>,
}

/// The list location of an `E` row.
#[derive(Debug, PartialEq, Eq)]
pub enum ElemRow {
    Field(String, String),
    Global(String),
    Local(String, String, u32, String),
    Param(String, String, u32, String),
}

impl Typed {
    pub fn parse(text: &str) -> Result<Typed, String> {
        let mut lines = text.lines();
        if lines.next() != Some("#fluff-typed-locations 1") {
            return Err("not a typed-locations sidecar (bad first line)".into());
        }
        let mut t = Typed::default();
        for (n, line) in lines.enumerate() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let bad = || format!("line {}: {line}", n + 2);
            let ord = |s: &str| s.parse::<u32>().map_err(|_| bad());
            match (f[0], f.len()) {
                ("F", 4) => t.fields.push(((f[1].into(), f[2].into()), f[3].into())),
                ("G", 3) => t.globals.push((f[1].into(), f[2].into())),
                ("L", 6) => t.locals.push(((f[1].into(), f[2].into(), ord(f[3])?, f[4].into()), f[5].into())),
                ("A", 6) => t.params.push(((f[1].into(), f[2].into(), ord(f[3])?, f[4].into()), f[5].into())),
                ("R", 5) => t.returns.push(((f[1].into(), f[2].into(), ord(f[3])?), f[4].into())),
                ("E", n) if n >= 2 => match (f[1], n) {
                    ("F", 5) => t.elements.push((ElemRow::Field(f[2].into(), f[3].into()), f[4].into())),
                    ("G", 4) => t.elements.push((ElemRow::Global(f[2].into()), f[3].into())),
                    ("L", 7) => t.elements.push((ElemRow::Local(f[2].into(), f[3].into(), ord(f[4])?, f[5].into()), f[6].into())),
                    ("A", 7) => t.elements.push((ElemRow::Param(f[2].into(), f[3].into(), ord(f[4])?, f[5].into()), f[6].into())),
                    _ => return Err(bad()),
                },
                _ => return Err(bad()),
            }
        }
        Ok(t)
    }
}

/// How a proven row compares with the inferred kinds of its location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cross {
    /// Every inferred value is of the proven kind.
    Agrees,
    /// The inferred kinds are wider: the row narrows the location (what a seeded solve would gain).
    Narrows,
    /// The inferred kinds and the proven kind share no value but null: one of the two is wrong.
    Disjoint,
    /// No location in the image has the row's key (a stale sidecar, or a name the image spells otherwise).
    NotFound,
}

/// The value bits (and object class, `ANY` for none) a row's kind allows, null included, and `HIDDEN` with a list or an object.
fn kind_bits(m: &Model, kind: &str) -> (u16, Vec<u32>) {
    let mut bits = NULL;
    let mut classes = Vec::new();
    for k in kind.split('|') {
        match k {
            "num" => bits |= NUM,
            "text" => bits |= STR,
            "path" => bits |= TYPE,
            "/list" | "/alist" => bits |= LIST,
            k if k.starts_with("/list/") => bits |= LIST,
            k => {
                bits |= OBJ;
                // An `/icon`, `/sound` or `/image` var also holds a resource file.
                if matches!(k, "/icon" | "/sound" | "/image") {
                    bits |= RES;
                }
                classes.push(m.hier.by_path.get(k.as_bytes()).copied().unwrap_or(ANY));
            }
        }
    }
    if bits & (LIST | OBJ) != 0 {
        // `initial()` of a list or object default built at creation (`Value::Hidden`) is a list or an object.
        bits |= HIDDEN;
    }
    (bits, classes)
}

pub fn cross(m: &Model, kind: &str, v: AVal) -> Cross {
    let (bits, classes) = kind_bits(m, kind);
    let h = &m.hier;
    let class_fits = |o: u32| classes.iter().any(|&c| c == ANY || h.is_sub(o, c));
    let class_meets = |o: u32| classes.iter().any(|&c| c == ANY || o == ANY || h.is_sub(o, c) || h.is_sub(c, o));
    let obj_ok = v.bits & OBJ == 0 || (v.obj != ANY && class_fits(v.obj));
    if v.bits & !bits == 0 && obj_ok {
        return Cross::Agrees;
    }
    let shared = v.bits & bits & !NULL;
    let meets = shared & !OBJ != 0 || (shared & OBJ != 0 && class_meets(v.obj));
    if v.bits & !NULL != 0 && !meets {
        Cross::Disjoint
    } else {
        Cross::Narrows
    }
}

/// The cross-check of every row: counts per row class, and the disagreements.
pub struct Checked {
    pub counts: Vec<(&'static str, Cross, usize)>,
    /// (location, proven kind, inferred).
    pub disjoint: Vec<(String, String, String)>,
    /// The first rows per class whose inferred kinds are wider than the proven kind: (location, proven kind, inferred).
    pub narrows: Vec<(String, String, String)>,
    /// Rows with no location in the image, the first few per class (a stale sidecar or a key the two spell differently).
    pub missing: Vec<String>,
}

/// One row with its location in the image (`None`: not found).
pub struct Located<'t> {
    pub class: &'static str,
    pub label: String,
    pub kind: &'t str,
    pub loc: Option<u32>,
}

/// Every row with its location: fields by (declaring type, name); globals by name (a name two globals share is no one location);
/// returns, locals and parameters by (owner, proc name, ordinal), a local by its name when the proc declares it once, a parameter by its name.
pub fn locate<'t>(m: &Model, t: &'t Typed) -> Vec<Located<'t>> {
    let image = m.image;
    let mut out = Vec::new();
    let mut fields: HashMap<(String, String), u32> = HashMap::new();
    for (i, f) in m.fields.fields.iter().enumerate() {
        fields.insert((crate::hier::type_label(image, f.root), image.text(f.name).to_string()), m.field_loc[i]);
    }
    for ((ty, name), kind) in &t.fields {
        out.push(Located { class: "fields", label: format!("{ty}/var/{name}"), kind, loc: fields.get(&(ty.clone(), name.clone())).copied() });
    }
    let mut globals: HashMap<String, Vec<u32>> = HashMap::new();
    for (g, d) in image.globals.iter().enumerate() {
        globals.entry(image.text(d.name).to_string()).or_default().push(m.global_loc[g]);
    }
    for (name, kind) in &t.globals {
        let loc = globals.get(name).filter(|v| v.len() == 1).map(|v| v[0]);
        out.push(Located { class: "globals", label: format!("global {name}"), kind, loc });
    }
    // Procs by (owner, name), in image order.
    let mut procs: HashMap<(String, String), Vec<u32>> = HashMap::new();
    for (p, d) in image.procs.iter().enumerate() {
        // The proc's name is the last segment of its path (`/proc/x`, `/obj/item/proc/x`); the image's `name` is the display name, which
        // `set name` changes. A path under `/proc/` is a global proc whatever list the image found it in.
        let Some(path) = d.path else { continue };
        let path = image.text(path);
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        let owner = match d.owner {
            _ if path.starts_with("/proc/") => "/".to_string(),
            ProcOwner::Type(ty) => crate::hier::type_label(image, ty.0),
            ProcOwner::Global => "/".to_string(),
            _ => continue,
        };
        procs.entry((owner, name)).or_default().push(p as u32);
    }
    let proc_of = |owner: &str, name: &str, ord: u32| procs.get(&(owner.to_string(), name.to_string())).and_then(|v| v.get(ord as usize)).copied();
    for ((owner, pname, ord), kind) in &t.returns {
        let loc = proc_of(owner, pname, *ord).map(|p| m.ret_loc(p));
        out.push(Located { class: "returns", label: format!("{owner}/proc/{pname}#{ord} return"), kind, loc });
    }
    for ((owner, pname, ord, local), kind) in &t.locals {
        let loc = proc_of(owner, pname, *ord).and_then(|p| {
            let d = &image.procs[p as usize];
            let hits: Vec<usize> = d.locals.iter().enumerate().filter(|(_, l)| image.text(l.name) == local.as_str()).map(|(i, _)| i).collect();
            // A name two locals of the proc share (two blocks) is not one location.
            match hits[..] {
                [i] => m.local_loc(p, i as u32),
                _ => None,
            }
        });
        out.push(Located { class: "locals", label: format!("{owner}/proc/{pname}#{ord} local {local}"), kind, loc });
    }
    for ((owner, pname, ord, param), kind) in &t.params {
        let loc = proc_of(owner, pname, *ord).and_then(|p| {
            let d = &image.procs[p as usize];
            let i = d.params.iter().position(|a| image.text(a.name) == param.as_str())?;
            m.arg_loc(p, i as u32)
        });
        out.push(Located { class: "params", label: format!("{owner}/proc/{pname}#{ord} param {param}"), kind, loc });
    }
    out
}

pub fn check(m: &Model, t: &Typed) -> Checked {
    let image = m.image;
    let mut counts: HashMap<(&'static str, Cross), usize> = HashMap::new();
    let mut disjoint = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    let mut missing_per: HashMap<&str, usize> = HashMap::new();
    let mut narrows = Vec::new();
    let mut narrows_per: HashMap<&str, usize> = HashMap::new();
    for r in locate(m, t) {
        let c = match r.loc {
            Some(l) => cross(m, r.kind, m.vals[l as usize]),
            None => Cross::NotFound,
        };
        *counts.entry((r.class, c)).or_default() += 1;
        if c == Cross::NotFound {
            // The first few per class, global procs (`//proc/`) and type procs counted apart.
            let n = missing_per.entry(if r.label.starts_with("//") { "global procs" } else { r.class }).or_default();
            *n += 1;
            if *n <= 8 {
                missing.push(r.label.clone());
            }
        }
        if c == Cross::Narrows {
            let n = narrows_per.entry(r.class).or_default();
            *n += 1;
            if *n <= 6 {
                narrows.push((r.label.clone(), r.kind.to_string(), m.hier.show(m.vals[r.loc.unwrap() as usize], image)));
            }
        }
        if c == Cross::Disjoint {
            disjoint.push((r.label, r.kind.to_string(), m.hier.show(m.vals[r.loc.unwrap() as usize], image)));
        }
    }
    let mut counts: Vec<_> = counts.into_iter().map(|((k, c), n)| (k, c, n)).collect();
    counts.sort();
    disjoint.sort();
    Checked { counts, disjoint, narrows, missing }
}

/// Seed the solve: every located row caps its location (`Model::caps`) before `solve()`, and the value already there is met with it.
/// Returns, per row class, the rows seeded and the rows with no location. A location two rows name (a `var/global` field and its
/// global) keeps the bits both allow and the classes of the narrower row.
pub fn seed(m: &mut Model, t: &Typed) -> Vec<(&'static str, usize, usize)> {
    let mut per: HashMap<&'static str, (usize, usize)> = HashMap::new();
    let mut rows = Vec::new();
    for r in locate(m, t) {
        let e = per.entry(r.class).or_default();
        match r.loc {
            Some(l) => {
                e.0 += 1;
                rows.push((l, kind_bits(m, r.kind)));
            }
            None => e.1 += 1,
        }
    }
    for (l, (bits, classes)) in rows {
        let cap = match m.caps.remove(&l) {
            Some(old) => Cap { bits: old.bits & bits, classes: if classes.contains(&ANY) { old.classes } else { classes } },
            None => Cap { bits, classes },
        };
        m.caps.insert(l, cap);
        let v = m.vals[l as usize];
        m.vals[l as usize] = m.capped(l, v);
    }
    let mut out: Vec<_> = per.into_iter().map(|(k, (a, b))| (k, a, b)).collect();
    out.sort();
    out
}

/// The cross-check as report text: one line per (class, outcome), then the first disagreements.
pub fn report(c: &Checked) -> String {
    let mut s = String::new();
    for (k, x, n) in &c.counts {
        let _ = writeln!(s, "typed-locations {k}: {x:?}: {n}");
    }
    let _ = writeln!(s, "typed-locations: {} proven rows share no value with the inferred kinds", c.disjoint.len());
    for (l, k, v) in c.disjoint.iter().take(40) {
        let _ = writeln!(s, "  disjoint: {l}: proven {k}, inferred {v}");
    }
    for (l, k, v) in &c.narrows {
        let _ = writeln!(s, "  narrows: {l}: proven {k}, inferred {v}");
    }
    for l in &c.missing {
        let _ = writeln!(s, "  not found: {l}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_five_row_classes() {
        let t = Typed::parse("#fluff-typed-locations 1\n#proven fields 1 of 2\nF\t/obj/item\tw_class\tnum\nG\tround_id\ttext\nL\t/obj\tpush\t0\tT\t/turf\nA\t/\tslot_of_turf\t0\tT\t/turf\nR\t/\tget_area\t0\t/area\nE\tF\t/mob\tactions\t/datum/action\nE\tL\t/\tf\t0\tL\t/obj\n").unwrap();
        assert_eq!(t.fields, vec![(("/obj/item".into(), "w_class".into()), "num".into())]);
        assert_eq!(t.globals, vec![("round_id".into(), "text".into())]);
        assert_eq!(t.locals, vec![(("/obj".into(), "push".into(), 0, "T".into()), "/turf".into())]);
        assert_eq!(t.params, vec![(("/".into(), "slot_of_turf".into(), 0, "T".into()), "/turf".into())]);
        assert_eq!(t.returns, vec![(("/".into(), "get_area".into(), 0), "/area".into())]);
        assert_eq!(t.elements, vec![(ElemRow::Field("/mob".into(), "actions".into()), "/datum/action".into()), (ElemRow::Local("/".into(), "f".into(), 0, "L".into()), "/obj".into())]);
    }

    #[test]
    fn refuses_another_file_and_a_short_row() {
        assert!(Typed::parse("#rustydream-type-infer 2\n").is_err());
        assert!(Typed::parse("#fluff-typed-locations 1\nF\t/obj\tx\n").is_err());
    }
}
