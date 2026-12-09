//! The inferred kinds as a table the generator loads (`runtime/docs/type_inference.md` section 8).
//!
//! Text, one row a line, tab-separated, keyed by symbols (never by image index), so a table written from one image reads
//! against another build of the same program:
//!
//! ```text
//! #rustydream-type-infer 2
//! #image procs=<n> types=<n> instructions=<n> mode=today
//! F  <root type path>  <var name>  <kind>
//! G  <global name>[#<ordinal>]  <kind>
//! P  <proc path>  <shape hash, 16 hex digits>  <ordinal among procs of that path>  <ret kind>  <src kind>  <dot kind>  <arg kinds>  <local kinds>
//! R  <proc path>  <shape hash>  <ordinal>  <pc>  <receiver class path>
//! ```
//!
//! A global's key is its name; when several globals share a name (the `var/static/x` of several procs), each is `<name>#<n>`, n its
//! ordinal among the globals of that name in image order (as a proc row's ordinal).
//!
//! Version 2 adds the list elements and the receiver rows (version 1 tables still read):
//! - a kind with the list bit whose lists are all followed (`runtime/docs/type_inference.md` section 2a) carries
//!   `;el=<bits>` (the items: what `for (x in L)`, `L[n]` and `pick(L)` give), `;elobj=<class>` when they can be objects,
//!   and for an associative list `;val=<bits>` / `;valobj=<class>` (what `L[key]` gives). No `el` means the elements are
//!   unknown.
//! - an `R` row is a field read or write or a call (`pc`: its instruction) whose receiver is always an object of that
//!   class or null, proven for every run of the instruction. Sites with no row have an unknown receiver.
//!
//! A `<kind>` is `<bits as 4 hex digits>` then, when the bit is set, `;obj=<class path>`, `;ty=<path>`, `;vars=<class path>`
//! (`any` for no known class). Bits: 1 null, 2 number, 4 text, 8 object, 16 list, 32 type path, 64 proc path, 128 resource,
//! 256 map instance, 512 built default (`initial()`), 1024 an object's `vars` list, 2048 `global.vars`; `0fff` with no
//! class is "unknown". Arg and local kinds are comma-separated in declaration order. A field row's kind holds for every
//! object whose type is the root or a subtype; a proc row's for every definition with that path and shape (the generator's
//! key: `bvm::aot::shape_hash`). Only `today` tables (the sound result) are written for use; a `limited` table is an estimate.

use std::collections::HashMap;

/// Each global's table key, by global index: its name, or `<name>#<n>` when several globals share the name (the statics of several
/// procs), n its ordinal among them in image order. Writer and loader both key by it, so same-named globals keep their own rows.
pub fn global_keys(image: &ProgramImage) -> Vec<String> {
    let mut count: HashMap<u32, u32> = HashMap::new();
    for g in &image.globals {
        *count.entry(g.name.0).or_insert(0) += 1;
    }
    let mut seen: HashMap<u32, u32> = HashMap::new();
    image
        .globals
        .iter()
        .map(|g| {
            let name = image.text(g.name).to_string();
            if count[&g.name.0] == 1 {
                return name;
            }
            let o = seen.entry(g.name.0).or_insert(0);
            let k = *o;
            *o += 1;
            format!("{name}#{k}")
        })
        .collect()
}
use std::fmt::Write as _;

use rustydream_image::{ProcId, ProgramImage};

use crate::lattice::*;
use crate::model::{Loc, Model};

pub const MAGIC: &str = "#rustydream-type-infer 2";
pub const MAGIC_V1: &str = "#rustydream-type-infer 1";

pub fn kind_text(m: &Model, v: AVal) -> String {
    let cls = |c: u32| crate::hier::type_label(m.image, c);
    let mut s = format!("{:04x}", v.bits);
    if v.has(OBJ) {
        let _ = write!(s, ";obj={}", cls(v.obj));
    }
    if v.has(TYPE) {
        let t = if v.ty != ANY && v.ty & PRIM != 0 { format!("prim{}", v.ty & 0xff) } else { cls(v.ty) };
        let _ = write!(s, ";ty={t}");
    }
    if v.has(VARS) {
        let _ = write!(s, ";vars={}", cls(v.vars));
    }
    if v.has(LIST) && v.bits & OPAQUE != OPAQUE {
        if let Some((items, vals)) = list_parts(m, v) {
            let _ = write!(s, ";el={:04x}", items.bits);
            if items.has(OBJ) {
                let _ = write!(s, ";elobj={}", cls(items.obj));
            }
            if let Some(vals) = vals {
                let _ = write!(s, ";val={:04x}", vals.bits);
                if vals.has(OBJ) {
                    let _ = write!(s, ";valobj={}", cls(vals.obj));
                }
            }
        }
    }
    s
}

/// The items and (for a list that can be associative) the values of a list value's cells; `None` when one of its lists is
/// not followed.
pub fn list_parts(m: &Model, v: AVal) -> Option<(AVal, Option<AVal>)> {
    let (mut items, mut vals, mut assoc) = (AVal::BOT, AVal::BOT, false);
    for c in m.members(v) {
        if c == TOP_CELL {
            return None;
        }
        let i = c as usize;
        if i >= m.cell_items.len() || m.cell_items[i] == u32::MAX {
            return None;
        }
        items = m.hier.join(items, m.vals[m.cell_items[i] as usize]);
        let vv = m.vals[m.cell_vals[i] as usize];
        if !vv.is_bot() {
            assoc = true;
            vals = m.hier.join(vals, vv);
        }
    }
    Some((items, assoc.then_some(vals)))
}

pub fn write(m: &Model, events: &[(u32, u32, crate::interp::Event)]) -> String {
    let image = m.image;
    let mut out = String::new();
    let _ = writeln!(out, "{MAGIC}");
    let _ = writeln!(out, "#image procs={} types={} instructions={} mode={}", image.procs.len(), image.types.len(), image.instruction_count(), "today");
    let gkeys = global_keys(image);
    for (i, l) in m.locs.iter().enumerate() {
        match l {
            Loc::Field(f) => {
                let v = m.vals[m.field_loc[*f as usize] as usize];
                let f = &m.fields.fields[*f as usize];
                let _ = writeln!(out, "F\t{}\t{}\t{}", crate::hier::type_label(image, f.root), image.text(f.name), kind_text(m, v));
                let _ = i;
            }
            Loc::Global(g) => {
                let _ = writeln!(out, "G\t{}\t{}", gkeys[*g as usize], kind_text(m, m.vals[i]));
            }
            _ => {}
        }
    }
    let mut ordinal: HashMap<Option<rustydream_image::StrId>, u32> = HashMap::new();
    for (p, d) in image.procs.iter().enumerate() {
        let o = ordinal.entry(d.path).or_insert(0);
        let k = *o;
        *o += 1;
        let p = p as u32;
        let path = crate::hier::proc_label(image, ProcId(p));
        let shape = rustydream_bvm::aot::shape_hash(image, ProcId(p));
        let args: Vec<String> = (0..d.params.len() as u32).map(|i| kind_text(m, m.vals[m.arg_loc(p, i).unwrap() as usize])).collect();
        let locals: Vec<String> = (0..d.locals.len() as u32).map(|i| kind_text(m, m.vals[m.local_loc(p, i).unwrap() as usize])).collect();
        let _ = writeln!(
            out,
            "P\t{path}\t{shape:016x}\t{k}\t{}\t{}\t{}\t{}\t{}",
            kind_text(m, m.vals[m.ret_loc(p) as usize]),
            kind_text(m, m.vals[m.src_loc(p) as usize]),
            kind_text(m, m.vals[m.dot_loc(p) as usize]),
            args.join(","),
            locals.join(",")
        );
    }
    // Receivers, per site: the join over every recorded run of the instruction; a site with any unknown receiver has no row.
    let mut recv: std::collections::BTreeMap<(u32, u32), Option<AVal>> = std::collections::BTreeMap::new();
    for (p, pc, e) in events {
        let r = match e {
            crate::interp::Event::FieldRead { recv, .. } | crate::interp::Event::FieldWrite { recv, .. } => {
                (recv.has(OBJ) && recv.obj != ANY && recv.bits & !(OBJ | NULL) == 0).then_some(AVal::obj(recv.obj))
            }
            crate::interp::Event::Call { recv, .. } => (*recv != ANY).then_some(AVal::obj(*recv)),
            _ => continue,
        };
        let slot = recv.entry((*p, *pc)).or_insert(r);
        *slot = match (*slot, r) {
            (Some(a), Some(b)) => Some(m.hier.join(a, b)).filter(|j| j.obj != ANY),
            _ => None,
        };
    }
    let mut ordinal: HashMap<Option<rustydream_image::StrId>, u32> = HashMap::new();
    let mut ords = Vec::with_capacity(image.procs.len());
    for d in image.procs.iter() {
        let o = ordinal.entry(d.path).or_insert(0);
        ords.push(*o);
        *o += 1;
    }
    for ((p, pc), r) in recv {
        let Some(r) = r else { continue };
        let shape = rustydream_bvm::aot::shape_hash(image, ProcId(p));
        let _ = writeln!(out, "R\t{}\t{shape:016x}\t{}\t{pc}\t{}", crate::hier::proc_label(image, ProcId(p)), ords[p as usize], crate::hier::type_label(image, r.obj));
    }
    out
}

/// A kind read back from a table: the bits and the class paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    pub bits: u16,
    pub obj: Option<String>,
    pub ty: Option<String>,
    pub vars: Option<String>,
    /// Version 2: the list items and associative values, when every list is followed.
    pub el: Option<u16>,
    pub el_obj: Option<String>,
    pub val: Option<u16>,
    pub val_obj: Option<String>,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        let mut parts = s.split(';');
        let bits = u16::from_str_radix(parts.next()?, 16).ok()?;
        let mut k = Kind { bits, obj: None, ty: None, vars: None, el: None, el_obj: None, val: None, val_obj: None };
        for p in parts {
            let (a, b) = p.split_once('=')?;
            match a {
                "obj" => k.obj = Some(b.to_string()),
                "ty" => k.ty = Some(b.to_string()),
                "vars" => k.vars = Some(b.to_string()),
                "el" => k.el = Some(u16::from_str_radix(b, 16).ok()?),
                "elobj" => k.el_obj = Some(b.to_string()),
                "val" => k.val = Some(u16::from_str_radix(b, 16).ok()?),
                "valobj" => k.val_obj = Some(b.to_string()),
                _ => return None,
            }
        }
        Some(k)
    }
    pub fn unknown(&self) -> bool {
        self.bits & OPAQUE == OPAQUE
    }
    /// Number only: a read needs no check that it is a number.
    pub fn number_only(&self) -> bool {
        self.bits == NUM
    }
}

#[derive(Clone, Debug)]
pub struct ProcRow {
    pub shape: u64,
    pub ordinal: u32,
    pub ret: Kind,
    pub src: Kind,
    pub dot: Kind,
    pub args: Vec<Kind>,
    pub locals: Vec<Kind>,
}

/// The reader the generator uses.
#[derive(Default, Debug)]
pub struct Table {
    pub fields: HashMap<(String, String), Kind>,
    pub globals: HashMap<String, Kind>,
    pub procs: HashMap<String, Vec<ProcRow>>,
    /// Receiver classes by (proc path, shape, ordinal, pc) (version 2).
    pub receivers: HashMap<(String, u64, u32, u32), String>,
}

impl Table {
    pub fn parse(text: &str) -> Result<Table, String> {
        let mut lines = text.lines();
        let first = lines.next();
        if first != Some(MAGIC) && first != Some(MAGIC_V1) {
            return Err("not a type-infer table (bad first line)".into());
        }
        let mut t = Table::default();
        let kinds = |s: &str| -> Result<Vec<Kind>, String> {
            if s.is_empty() {
                return Ok(Vec::new());
            }
            s.split(',').map(|k| Kind::parse(k).ok_or_else(|| format!("bad kind {k}"))).collect()
        };
        for (n, line) in lines.enumerate() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let bad = || format!("line {}: {line}", n + 2);
            match f[0] {
                "F" if f.len() == 4 => {
                    t.fields.insert((f[1].to_string(), f[2].to_string()), Kind::parse(f[3]).ok_or_else(bad)?);
                }
                "G" if f.len() == 3 => {
                    t.globals.insert(f[1].to_string(), Kind::parse(f[2]).ok_or_else(bad)?);
                }
                "P" if f.len() == 9 => {
                    let row = ProcRow {
                        shape: u64::from_str_radix(f[2], 16).map_err(|_| bad())?,
                        ordinal: f[3].parse().map_err(|_| bad())?,
                        ret: Kind::parse(f[4]).ok_or_else(bad)?,
                        src: Kind::parse(f[5]).ok_or_else(bad)?,
                        dot: Kind::parse(f[6]).ok_or_else(bad)?,
                        args: kinds(f[7])?,
                        locals: kinds(f[8])?,
                    };
                    t.procs.entry(f[1].to_string()).or_default().push(row);
                }
                "R" if f.len() == 6 => {
                    let key = (f[1].to_string(), u64::from_str_radix(f[2], 16).map_err(|_| bad())?, f[3].parse().map_err(|_| bad())?, f[4].parse().map_err(|_| bad())?);
                    t.receivers.insert(key, f[5].to_string());
                }
                _ => return Err(bad()),
            }
        }
        Ok(t)
    }

    /// The row of a proc of `image` (by path and shape; `None` when the table has no row of that shape: the proc changed).
    pub fn proc_row(&self, image: &ProgramImage, p: ProcId) -> Option<&ProcRow> {
        let path = crate::hier::proc_label(image, p);
        let shape = rustydream_bvm::aot::shape_hash(image, p);
        self.procs.get(&path)?.iter().find(|r| r.shape == shape)
    }
}
