//! The store check (test-only, `check` feature): compares every store a run of the interpreter makes with the inferred
//! set of the location it lands in, and writes what fell outside (`runtime/docs/type_inference.md` section 9).
//!
//! It is installed by bworld's `infer-check` feature (`BVM_INFER_CHECK=<image>`), solves the "today" model of that image
//! in process, and looks every store up by id (the run and the analysis read the same image). With
//! `BVM_INFER_CHECK_TABLE=<table>` it checks a table written by `type-infer --table` instead of solving: the kinds the
//! generator would read, loaded onto the model's locations (fields, globals, and every proc's return, `.`, arguments and
//! locals; the table's `src` column is not checked). The shipped runtime has no
//! such check: nothing depends on it, it only proves the analysis on a real run.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use rustydream_bvm::infercheck::{Place, Seen, StoreCheck};
use rustydream_image::ProgramImage;

use crate::lattice::*;
use crate::model::Model;

pub struct Checker {
    model: Model<'static>,
    out: PathBuf,
    stores: u64,
    checked: u64,
    unresolved: u64,
    /// (location, kind seen) -> (count, the seen class)
    bad: HashMap<(u32, u16), (u64, Option<u32>)>,
}

impl Checker {
    pub fn new(image: &'static ProgramImage, out: PathBuf) -> Checker {
        let mut model = Model::new(image);
        match std::env::var_os("BVM_INFER_CHECK_TABLE") {
            Some(t) => {
                let text = std::fs::read_to_string(&t).unwrap_or_else(|e| panic!("[infer-check] read {}: {e}", t.to_string_lossy()));
                let table = crate::table::Table::parse(&text).unwrap_or_else(|e| panic!("[infer-check] table: {e}"));
                let missing = load_table(&mut model, &table);
                eprintln!("[infer-check] table {} loaded onto {} locations ({missing} procs with no row); violations go to {}", t.to_string_lossy(), model.locs.len(), out.display());
            }
            None => {
                model.solve();
                eprintln!("[infer-check] model solved: {} locations in {:.1} s; violations go to {}", model.locs.len(), model.elapsed, out.display());
            }
        }
        Checker { model, out, stores: 0, checked: 0, unresolved: 0, bad: HashMap::new() }
    }

    fn loc(&self, place: Place) -> Option<u32> {
        let m = &self.model;
        match place {
            Place::Local(p, i) => m.local_loc(p.0, i),
            Place::Arg(p, i) => m.arg_loc(p.0, i),
            Place::Dot(p) => Some(m.dot_loc(p.0)),
            // A guarded dispatch proc's own return is not analysed: each call of it is modelled at its site (`Interp::guarded_call`).
            Place::Ret(p) if m.guard.home.contains(&p.0) => None,
            Place::Ret(p) => Some(m.ret_loc(p.0)),
            Place::Global(i) => m.global_loc.get(i as usize).copied(),
            Place::Field(Some(t), name) => m.fields.resolve(&m.hier, t.0, name.0).map(|f| m.field_loc[f as usize]),
            Place::Field(None, _) => None,
        }
    }

    /// Whether the inferred set `v` holds the stored value.
    fn holds(&self, v: AVal, s: Seen) -> bool {
        if v.bits & s.bits == 0 {
            return false;
        }
        let h = &self.model.hier;
        let sub = |want: u32| want == ANY || s.class.is_none_or(|c| h.is_sub(c.0, want));
        match s.bits {
            OBJ => sub(v.obj),
            VARS => sub(v.vars),
            TYPE => match s.class {
                // An inferred type path is a path at or below `ty` (paths join to their nearest common ancestor).
                Some(t) => v.ty == ANY || (v.ty & PRIM == 0 && h.is_sub(t.0, v.ty)),
                None => v.ty == ANY || v.ty == (PRIM | s.prim as u32),
            },
            _ => true,
        }
    }
}

/// Put a table's kinds on the model's locations (every other location stays empty). Returns the procs with no row.
fn load_table(m: &mut Model, t: &crate::table::Table) -> usize {
    let image = m.image;
    let mut by_path: HashMap<String, u32> = HashMap::new();
    for i in 0..image.types.len() as u32 {
        by_path.insert(crate::hier::type_label(image, i), i);
    }
    let cls = |s: &Option<String>| -> u32 {
        match s.as_deref() {
            None | Some("any") => ANY,
            Some(p) if p.starts_with("prim") => PRIM | p[4..].parse::<u32>().unwrap_or(0),
            Some(p) => by_path.get(p).copied().unwrap_or(ANY),
        }
    };
    let val = |k: &crate::table::Kind| -> AVal {
        let mut v = AVal::BOT;
        v.bits = k.bits;
        if v.has(OBJ) {
            v.obj = cls(&k.obj);
        }
        if v.has(TYPE) {
            v.ty = cls(&k.ty);
        }
        if v.has(VARS) {
            v.vars = cls(&k.vars);
        }
        v
    };
    for (i, f) in m.fields.fields.iter().enumerate() {
        let key = (crate::hier::type_label(image, f.root), image.text(f.name).to_string());
        if let Some(k) = t.fields.get(&key) {
            let l = m.field_loc[i] as usize;
            m.vals[l] = val(k);
        }
    }
    let gkeys = crate::table::global_keys(image);
    for (g, &l) in m.global_loc.clone().iter().enumerate() {
        if let Some(k) = t.globals.get(&gkeys[g]) {
            m.vals[l as usize] = val(k);
        }
    }
    let mut missing = 0;
    let mut ordinal: HashMap<Option<rustydream_image::StrId>, u32> = HashMap::new();
    for p in 0..image.procs.len() as u32 {
        let o = ordinal.entry(image.procs[p as usize].path).or_insert(0);
        let ord = *o;
        *o += 1;
        let shape = rustydream_bvm::aot::shape_hash(image, rustydream_image::ProcId(p));
        let row = t.procs.get(&crate::hier::proc_label(image, rustydream_image::ProcId(p))).and_then(|rows| rows.iter().find(|r| r.shape == shape && r.ordinal == ord));
        let Some(row) = row else {
            missing += 1;
            continue;
        };
        let (r, d) = (m.ret_loc(p), m.dot_loc(p));
        m.vals[r as usize] = val(&row.ret);
        m.vals[d as usize] = val(&row.dot);
        for (i, k) in row.args.iter().enumerate() {
            if let Some(l) = m.arg_loc(p, i as u32) {
                m.vals[l as usize] = val(k);
            }
        }
        for (i, k) in row.locals.iter().enumerate() {
            if let Some(l) = m.local_loc(p, i as u32) {
                m.vals[l as usize] = val(k);
            }
        }
    }
    missing
}

impl StoreCheck for Checker {
    fn store(&mut self, place: Place, seen: Seen) {
        self.stores += 1;
        let Some(l) = self.loc(place) else {
            self.unresolved += 1;
            return;
        };
        self.checked += 1;
        let v = self.model.vals[l as usize];
        if !self.holds(v, seen) {
            let e = self.bad.entry((l, seen.bits)).or_insert((0, seen.class.map(|c| c.0)));
            e.0 += 1;
        }
    }

    fn finish(&mut self) {
        let m = &self.model;
        let image = m.image;
        let mut rows: Vec<_> = self.bad.iter().collect();
        rows.sort_by(|a, b| b.1.0.cmp(&a.1.0));
        let mut s = String::new();
        let _ = writeln!(s, "# infer-check: {} stores, {} checked, {} with no analysed location, {} violating locations", self.stores, self.checked, self.unresolved, rows.len());
        for ((l, bits), (n, class)) in rows {
            let seen = AVal { bits: *bits, obj: class.unwrap_or(ANY), vars: class.unwrap_or(ANY), ty: class.unwrap_or(ANY), ..AVal::BOT };
            let why = match m.root_of(*l) {
                Some((cat, a, b)) => format!("{cat:?} {a} {b}"),
                None => String::from("-"),
            };
            let _ = writeln!(s, "{n}\t{}\tinferred {}\tstored {}\troot {why}", m.loc_label(*l), m.hier.show(m.vals[*l as usize], image), m.hier.show(seen, image));
        }
        if let Err(e) = std::fs::write(&self.out, &s) {
            eprintln!("[infer-check] {}: {e}", self.out.display());
        }
        eprintln!("[infer-check] {} stores checked, {} violating locations (written to {})", self.checked, self.bad.len(), self.out.display());
    }
}
