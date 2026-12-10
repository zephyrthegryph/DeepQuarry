//! The typed-locations sidecar read beside the image (`doc/rewrite/proposals/typed_fields.md` section 7b, decision 7). The build's
//! store rule (`analyze sem typed-locations`, tools/analyze/src/sem/field_census/typed_locations.rs) writes only the declared types it
//! proved: every value a location can hold is of the declared kind or null. This reads those rows, finds each one's location in the
//! image, and compares it with what the analysis infers. A proven row and an inferred kind that share no value is a bug in one of the
//! two (the free cross-check); a proven row narrower than the inferred kind is what the table could seed.
//!
//! Rows (tab-separated; `#` lines are comments): `F <declaring type> <var> <kind>`, `G <name> <kind>`,
//! `L <owner type> <proc> <ordinal> <local> <kind>`, `R <owner type> <proc> <ordinal> <kind>`. `kind`: `num`, `text`, `path`, a type
//! path, or several joined by `|`. The ordinal is the definition's place among the owner's procs of that name in image order (`/` owns the
//! global procs).

use std::collections::HashMap;
use std::fmt::Write as _;

use rustydream_image::ProcOwner;

use crate::lattice::*;
use crate::model::Model;

/// The proven rows, keyed by symbols.
#[derive(Default, Debug)]
pub struct Typed {
    pub fields: Vec<((String, String), String)>,
    pub globals: Vec<(String, String)>,
    pub locals: Vec<((String, String, u32, String), String)>,
    pub returns: Vec<((String, String, u32), String)>,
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
                ("R", 5) => t.returns.push(((f[1].into(), f[2].into(), ord(f[3])?), f[4].into())),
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

/// The value bits (and object class, `ANY` for none) a row's kind allows, null included.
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
    /// Rows with no location in the image, the first few per class (a stale sidecar or a key the two spell differently).
    pub missing: Vec<String>,
}

pub fn check(m: &Model, t: &Typed) -> Checked {
    let image = m.image;
    let mut counts: HashMap<(&'static str, Cross), usize> = HashMap::new();
    let mut disjoint = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    let mut missing_per: HashMap<&str, usize> = HashMap::new();
    let mut note = |class: &'static str, label: String, kind: &str, loc: Option<u32>| {
        let c = match loc {
            Some(l) => cross(m, kind, m.vals[l as usize]),
            None => Cross::NotFound,
        };
        *counts.entry((class, c)).or_default() += 1;
        if c == Cross::NotFound {
            // The first few per class, global procs (`//proc/`) and type procs counted apart.
            let n = missing_per.entry(if label.starts_with("//") { "global procs" } else { class }).or_default();
            *n += 1;
            if *n <= 8 {
                missing.push(label.clone());
            }
        }
        if c == Cross::Disjoint {
            disjoint.push((label, kind.to_string(), m.hier.show(m.vals[loc.unwrap() as usize], image)));
        }
    };
    let mut fields: HashMap<(String, String), u32> = HashMap::new();
    for (i, f) in m.fields.fields.iter().enumerate() {
        fields.insert((crate::hier::type_label(image, f.root), image.text(f.name).to_string()), m.field_loc[i]);
    }
    for ((ty, name), kind) in &t.fields {
        note("fields", format!("{ty}/var/{name}"), kind, fields.get(&(ty.clone(), name.clone())).copied());
    }
    let mut globals: HashMap<String, Vec<u32>> = HashMap::new();
    for (g, d) in image.globals.iter().enumerate() {
        globals.entry(image.text(d.name).to_string()).or_default().push(m.global_loc[g]);
    }
    for (name, kind) in &t.globals {
        // A name two globals share is not one location: not found.
        let loc = globals.get(name).filter(|v| v.len() == 1).map(|v| v[0]);
        note("globals", format!("global {name}"), kind, loc);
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
        note("returns", format!("{owner}/proc/{pname}#{ord} return"), kind, loc);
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
        note("locals", format!("{owner}/proc/{pname}#{ord} local {local}"), kind, loc);
    }
    let mut counts: Vec<_> = counts.into_iter().map(|((k, c), n)| (k, c, n)).collect();
    counts.sort();
    disjoint.sort();
    Checked { counts, disjoint, missing }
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
    for l in &c.missing {
        let _ = writeln!(s, "  not found: {l}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_four_row_classes() {
        let t = Typed::parse("#fluff-typed-locations 1\n#proven fields 1 of 2\nF\t/obj/item\tw_class\tnum\nG\tround_id\ttext\nL\t/obj\tpush\t0\tT\t/turf\nR\t/\tget_area\t0\t/area\n").unwrap();
        assert_eq!(t.fields, vec![(("/obj/item".into(), "w_class".into()), "num".into())]);
        assert_eq!(t.globals, vec![("round_id".into(), "text".into())]);
        assert_eq!(t.locals, vec![(("/obj".into(), "push".into(), 0, "T".into()), "/turf".into())]);
        assert_eq!(t.returns, vec![(("/".into(), "get_area".into(), 0), "/area".into())]);
    }

    #[test]
    fn refuses_another_file_and_a_short_row() {
        assert!(Typed::parse("#rustydream-type-infer 2\n").is_err());
        assert!(Typed::parse("#fluff-typed-locations 1\nF\t/obj\tx\n").is_err());
    }
}
