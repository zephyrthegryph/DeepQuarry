//! The inferred kinds as a table the generator loads (`runtime/docs/type_inference.md` section 8).
//!
//! Text, one row a line, tab-separated, keyed by symbols (never by image index), so a table written from one image reads
//! against another build of the same program:
//!
//! ```text
//! #rustydream-type-infer 1
//! #image procs=<n> types=<n> instructions=<n> mode=today
//! F  <root type path>  <var name>  <kind>
//! G  <global name>  <kind>
//! P  <proc path>  <shape hash, 16 hex digits>  <ordinal among procs of that path>  <ret kind>  <src kind>  <dot kind>  <arg kinds>  <local kinds>
//! ```
//!
//! A `<kind>` is `<bits as 4 hex digits>` then, when the bit is set, `;obj=<class path>`, `;ty=<path>`, `;vars=<class path>`
//! (`any` for no known class). Bits: 1 null, 2 number, 4 text, 8 object, 16 list, 32 type path, 64 proc path, 128 resource,
//! 256 map instance, 512 built default (`initial()`), 1024 an object's `vars` list, 2048 `global.vars`; `0fff` with no
//! class is "unknown". Arg and local kinds are comma-separated in declaration order. A field row's kind holds for every
//! object whose type is the root or a subtype; a proc row's for every definition with that path and shape (the generator's
//! key: `bvm::aot::shape_hash`). Only `today` tables (the sound result) are written for use; a `limited` table is an estimate.

use std::collections::HashMap;
use std::fmt::Write as _;

use rustydream_image::{ProcId, ProgramImage};

use crate::lattice::*;
use crate::model::{Loc, Mode, Model};

pub const MAGIC: &str = "#rustydream-type-infer 1";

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
    s
}

pub fn write(m: &Model) -> String {
    let image = m.image;
    let mut out = String::new();
    let _ = writeln!(out, "{MAGIC}");
    let _ = writeln!(out, "#image procs={} types={} instructions={} mode={}", image.procs.len(), image.types.len(), image.instruction_count(), if m.mode == Mode::Today { "today" } else { "limited" });
    for (i, l) in m.locs.iter().enumerate() {
        match l {
            Loc::Field(f) => {
                let v = m.vals[m.field_loc[*f as usize] as usize];
                let f = &m.fields.fields[*f as usize];
                let _ = writeln!(out, "F\t{}\t{}\t{}", crate::hier::type_label(image, f.root), image.text(f.name), kind_text(m, v));
                let _ = i;
            }
            Loc::Global(g) => {
                let _ = writeln!(out, "G\t{}\t{}", image.text(image.globals[*g as usize].name), kind_text(m, m.vals[i]));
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
    out
}

/// A kind read back from a table: the bits and the class paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    pub bits: u16,
    pub obj: Option<String>,
    pub ty: Option<String>,
    pub vars: Option<String>,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        let mut parts = s.split(';');
        let bits = u16::from_str_radix(parts.next()?, 16).ok()?;
        let mut k = Kind { bits, obj: None, ty: None, vars: None };
        for p in parts {
            let (a, b) = p.split_once('=')?;
            match a {
                "obj" => k.obj = Some(b.to_string()),
                "ty" => k.ty = Some(b.to_string()),
                "vars" => k.vars = Some(b.to_string()),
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
}

impl Table {
    pub fn parse(text: &str) -> Result<Table, String> {
        let mut lines = text.lines();
        if lines.next() != Some(MAGIC) {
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
                "P" if f.len() == 10 => {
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
