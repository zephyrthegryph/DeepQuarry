//! The report: locations by category and kind, unknowns by cause, the escape sites ranked by what they cost, the
//! boot-weighted shares (field reads and writes, number checks, calls), examples (`runtime/docs/type_inference.md`).

use std::collections::HashMap;
use std::fmt::Write;

use rustydream_image::{ProcId, ProgramImage};

use crate::interp::Event;
use crate::lattice::*;
use crate::model::{Cat, EscKind, Loc, Model};

/// What one location's set is, for the count tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Never,
    Null,
    Num,
    NumOrNull,
    Text,
    TextOrNull,
    Obj,
    ObjOrNull,
    List,
    ListOrNull,
    Path,
    PathOrNull,
    OtherSingle,
    OtherSingleOrNull,
    Mixed,
    Unknown,
}

impl Class {
    pub fn of(v: AVal) -> Class {
        let b = v.bits;
        if b == 0 {
            return Class::Never;
        }
        if b & OPAQUE == OPAQUE {
            return Class::Unknown;
        }
        let nn = b & !NULL;
        let null = b & NULL != 0;
        if nn == 0 {
            return Class::Null;
        }
        if nn.count_ones() > 1 {
            return Class::Mixed;
        }
        match (nn, null) {
            (NUM, false) => Class::Num,
            (NUM, true) => Class::NumOrNull,
            (STR, false) => Class::Text,
            (STR, true) => Class::TextOrNull,
            (OBJ, false) => Class::Obj,
            (OBJ, true) => Class::ObjOrNull,
            (LIST, false) => Class::List,
            (LIST, true) => Class::ListOrNull,
            (TYPE, false) => Class::Path,
            (TYPE, true) => Class::PathOrNull,
            (_, false) => Class::OtherSingle,
            (_, true) => Class::OtherSingleOrNull,
        }
    }
    /// One kind of value, null allowed.
    pub fn single(self) -> bool {
        !matches!(self, Class::Never | Class::Mixed | Class::Unknown)
    }
    pub fn name(self) -> &'static str {
        match self {
            Class::Never => "never written",
            Class::Null => "null only",
            Class::Num => "number",
            Class::NumOrNull => "number or null",
            Class::Text => "text",
            Class::TextOrNull => "text or null",
            Class::Obj => "one class",
            Class::ObjOrNull => "one class or null",
            Class::List => "list",
            Class::ListOrNull => "list or null",
            Class::Path => "type path",
            Class::PathOrNull => "type path or null",
            Class::OtherSingle => "other single kind",
            Class::OtherSingleOrNull => "other single kind or null",
            Class::Mixed => "mixed (known kinds)",
            Class::Unknown => "unknown",
        }
    }
    pub const ALL: [Class; 16] = [
        Class::Never,
        Class::Null,
        Class::Num,
        Class::NumOrNull,
        Class::Text,
        Class::TextOrNull,
        Class::Obj,
        Class::ObjOrNull,
        Class::List,
        Class::ListOrNull,
        Class::Path,
        Class::PathOrNull,
        Class::OtherSingle,
        Class::OtherSingleOrNull,
        Class::Mixed,
        Class::Unknown,
    ];
}

pub fn category(l: Loc) -> &'static str {
    match l {
        Loc::Field(_) => "type fields",
        Loc::Builtin(_) => "builtin vars",
        Loc::Global(_) => "globals",
        Loc::Usr => "usr",
        Loc::Ret(_) => "returns",
        Loc::Src(_) => "src",
        Loc::Dot(_) => "dot",
        Loc::Arg(..) => "params",
        Loc::Local(..) => "locals",
        Loc::Sink(..) => "wide call slots",
        Loc::Items(_) | Loc::Values(_) => "list elements",
        Loc::Extra(_) => "extra args",
        Loc::Agg(_) => "by-name aggregates",
    }
}

pub const CATEGORIES: [&str; 7] = ["type fields", "globals", "params", "locals", "returns", "dot", "builtin vars"];

/// Executions per (proc, opcode name), from a boot profile's sampled stacks (`BVM_PROFILE_STACKS`): every 64th instruction
/// is sampled, so a sample stands for 64 runs.
pub struct Profile {
    pub runs: HashMap<(u32, String), f64>,
    pub matched: usize,
    pub unmatched: usize,
    pub total_samples: f64,
}

impl Profile {
    /// Read a profile directory and map its proc indices to `image`'s procs by path, file and line (then path alone).
    pub fn load(dir: &std::path::Path, image: &ProgramImage) -> std::io::Result<Profile> {
        let procs = std::fs::read_to_string(dir.join("procs.tsv"))?;
        let mut by_key: HashMap<(String, String, String), Vec<u32>> = HashMap::new();
        let mut by_path: HashMap<String, Vec<u32>> = HashMap::new();
        for (i, d) in image.procs.iter().enumerate() {
            let path = d.path.map(|s| image.text(s)).unwrap_or_default();
            let (file, line) = d.source.map(|s| (image.text(s.file), s.line.to_string())).unwrap_or_default();
            by_key.entry((path.clone(), file, line)).or_default().push(i as u32);
            by_path.entry(path).or_default().push(i as u32);
        }
        let mut map: HashMap<u32, u32> = HashMap::new();
        let (mut matched, mut unmatched) = (0, 0);
        for line in procs.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 2 {
                continue;
            }
            let Ok(idx) = f[0].parse::<u32>() else { continue };
            let key = (f[1].to_string(), f.get(2).unwrap_or(&"").to_string(), f.get(3).unwrap_or(&"").to_string());
            let hit = by_key.get(&key).filter(|v| v.len() == 1).map(|v| v[0]).or_else(|| by_path.get(f[1]).filter(|v| v.len() == 1).map(|v| v[0]));
            match hit {
                Some(p) => {
                    map.insert(idx, p);
                    matched += 1;
                }
                None => unmatched += 1,
            }
        }
        let mut runs: HashMap<(u32, String), f64> = HashMap::new();
        let mut total = 0.0;
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".stacks.tsv") {
                continue;
            }
            let text = std::fs::read_to_string(e.path())?;
            for line in text.lines() {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() < 4 {
                    continue;
                }
                let samples: f64 = f[1].parse().unwrap_or(0.0);
                let frames: Vec<&str> = f[3].split(';').collect();
                let Some(leaf) = frames.last() else { continue };
                let op = leaf.trim_start_matches("fast:").trim_start_matches("op:").to_string();
                let Some(own) = frames.iter().rev().skip(1).find_map(|x| x.parse::<u32>().ok().filter(|v| *v < 0x4000_0000)) else { continue };
                total += samples * 64.0;
                if let Some(&p) = map.get(&own) {
                    *runs.entry((p, op)).or_default() += samples * 64.0;
                }
            }
        }
        Ok(Profile { runs, matched, unmatched, total_samples: total })
    }
}

/// Per instruction: its opcode name and the events the recording pass gave it.
pub struct Sites<'e> {
    pub by_site: HashMap<(u32, u32), Vec<&'e Event>>,
}

impl<'e> Sites<'e> {
    pub fn new(events: &'e [(u32, u32, Event)]) -> Sites<'e> {
        let mut by_site: HashMap<(u32, u32), Vec<&Event>> = HashMap::new();
        for (p, pc, e) in events {
            by_site.entry((*p, *pc)).or_default().push(e);
        }
        Sites { by_site }
    }
}

fn op_name(op: u32) -> &'static str {
    rustydream_bvm::ops::lookup(op).map(|r| r.name).unwrap_or("?")
}

/// Weight of each instruction: the proc's runs of that opcode split evenly over its instructions of that opcode.
pub fn site_weights(image: &ProgramImage, prof: &Profile) -> HashMap<(u32, u32), f64> {
    let mut out = HashMap::new();
    let mut per: HashMap<(u32, &'static str), Vec<u32>> = HashMap::new();
    for (p, d) in image.procs.iter().enumerate() {
        per.clear();
        for (pc, insn) in d.code.iter().enumerate() {
            per.entry((p as u32, op_name(insn.opcode))).or_default().push(pc as u32);
        }
        for ((p, name), pcs) in &per {
            if let Some(r) = prof.runs.get(&(*p, name.to_string())) {
                let w = r / pcs.len() as f64;
                for pc in pcs {
                    out.insert((*p, *pc), w);
                }
            }
        }
    }
    out
}

pub fn line_of(image: &ProgramImage, p: u32, pc: u32) -> String {
    let d = &image.procs[p as usize];
    let mut file = d.source.map(|s| image.text(s.file)).unwrap_or_default();
    let mut line = d.source.map(|s| s.line).unwrap_or(0);
    for insn in &d.code[..(pc as usize + 1).min(d.code.len())] {
        match insn.opcode {
            0x84 => {
                if let Some(rustydream_image::Operand::Str(s)) = insn.operands.first() {
                    file = image.text(*s);
                }
            }
            0x85 => {
                if let Some(rustydream_image::Operand::Word(w)) = insn.operands.first() {
                    line = *w;
                }
            }
            _ => {}
        }
    }
    format!("{file}:{line}")
}

/// The whole report as markdown, plus a summary for the console.
pub struct Report {
    pub markdown: String,
    pub summary: String,
}

/// Counts of one category of locations.
#[derive(Clone, Copy, Default, Debug)]
pub struct CatCounts {
    pub total: usize,
    pub single: usize,
    pub num: usize,
    pub num_or_null: usize,
    pub unknown: usize,
    /// Locations that can hold a list; of those, the ones whose elements are one kind, and one class of object.
    pub lists: usize,
    pub lists_one_kind: usize,
    pub lists_one_class: usize,
    /// Declarable with the proven type (`declared::declarable`).
    pub declarable: usize,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Boot {
    pub getvar: f64,
    pub field_reads: f64,
    pub field_single: f64,
    pub field_num: f64,
    pub field_known_recv: f64,
    pub slot_reads: f64,
    pub slot_num: f64,
    pub slot_num_null: f64,
    pub field_writes: f64,
    pub field_write_single: f64,
    pub arith: f64,
    pub arith_num: f64,
    pub arith_num_null: f64,
    pub calls: f64,
    pub calls_one: f64,
    pub calls_nosleep: f64,
    pub calls_dynamic: f64,
    pub calls_wide: f64,
    pub calls_wide_known: f64,
    pub calls_known_recv: f64,
}

/// What the report keeps of one run (a mode, with list elements followed or not), so its model can be dropped.
pub struct RunStats {
    pub label: String,
    pub solve_s: f64,
    pub analyses: u64,
    pub escaped_vars: bool,
    pub cats: HashMap<&'static str, CatCounts>,
    pub never_null: usize,
    pub never_null_init: usize,
    pub boot: Option<Boot>,
    pub causes: Vec<(String, usize)>,
    pub cause_sites: Vec<(String, String, usize)>,
    /// The same for the unknown type fields and parameters only (what a contract on them would need).
    pub contract_sites: Vec<(String, String, usize)>,
    pub list_esc: Vec<(String, u32)>,
    pub list_esc_sites: Vec<(String, String, u32)>,
    pub cells: usize,
    pub groups: usize,
    pub fields_agree: HashMap<String, usize>,
    pub params_agree: HashMap<String, usize>,
    pub refused: Vec<(String, String, String, String)>,
    pub hot_num: Vec<(String, f64)>,
}

pub const RUN_CATEGORIES: [&str; 5] = ["type fields", "globals", "params", "locals", "returns"];

/// The element set of a list value: the items of its cells (unknown for an untracked list).
pub fn list_elems(m: &Model, v: AVal) -> AVal {
    let mut e = AVal::BOT;
    for c in m.members(v) {
        if c == TOP_CELL {
            return m.opaque();
        }
        let i = c as usize;
        if i < m.cell_items.len() && m.cell_items[i] != u32::MAX {
            e = m.hier.join(e, m.vals[m.cell_items[i] as usize]);
        }
    }
    e
}

pub fn run_stats(label: &str, m: &Model, events: &[(u32, u32, Event)], prof: Option<&Profile>, sleep: &rustydream_aot_gen::sleep::Analysis, decls: Option<&crate::declared::Decls>) -> RunStats {
    let image = m.image;
    let mut cats: HashMap<&'static str, CatCounts> = HashMap::new();
    for (i, l) in m.locs.iter().enumerate() {
        if let Loc::Field(f) = l {
            if m.field_loc[*f as usize] != i as u32 {
                continue;
            }
        }
        let c = category(*l);
        if !RUN_CATEGORIES.contains(&c) {
            continue;
        }
        let v = m.vals[i];
        let k = Class::of(v);
        let e = cats.entry(c).or_default();
        e.total += 1;
        if k.single() {
            e.single += 1;
        }
        if k == Class::Num {
            e.num += 1;
        }
        if k == Class::NumOrNull {
            e.num_or_null += 1;
        }
        if k == Class::Unknown {
            e.unknown += 1;
        }
        if crate::declared::declarable(m, v).is_some() {
            e.declarable += 1;
        }
        if v.has(LIST) && k != Class::Unknown {
            e.lists += 1;
            let el = list_elems(m, v);
            let ek = Class::of(el);
            if ek.single() {
                e.lists_one_kind += 1;
                if el.without(NULL).bits == OBJ && el.obj != ANY {
                    e.lists_one_class += 1;
                }
            }
        }
    }
    let (mut never_null, mut never_null_init) = (0, 0);
    for (i, l) in m.locs.iter().enumerate() {
        let Loc::Field(f) = l else { continue };
        if m.field_loc[*f as usize] != i as u32 {
            continue;
        }
        let v = m.vals[i];
        if v.bits != 0 && !v.has(NULL) && !v.has(OBJ) {
            never_null += 1;
        }
        let init_null = m.fields.fields[*f as usize].defaults.iter().all(|(_, c)| matches!(c, rustydream_image::Const::Null | rustydream_image::Const::Hidden(_)));
        if v.has(NULL) && init_null && Class::of(v.without(NULL)).single() {
            never_null_init += 1;
        }
    }
    // Unknowns by cause: the root the chain of writes that grew each location ends at; else, walking that chain back, the
    // first by-name or unknown-receiver write of an unknown value that reaches a location on it.
    let mut esc_hit: HashMap<u32, usize> = HashMap::new();
    for (k, e) in m.escapes.iter().enumerate() {
        if Class::of(e.value) != Class::Unknown {
            continue;
        }
        let hit: std::rc::Rc<[u32]> = match e.kind {
            EscKind::VarsByName | EscKind::VarsByLiteralName | EscKind::UntrackedListByName => m.by_name_locs(e.class, e.kind == EscKind::VarsByLiteralName),
            EscKind::GlobalVarsByName => m.global_loc.clone().into(),
            EscKind::UnknownReceiverWrite => match escape_name(m, e) {
                Some(n) => m.field_locs(ANY, n),
                None => continue,
            },
            _ => continue,
        };
        for &l in hit.iter() {
            esc_hit.entry(l).or_insert(k);
        }
    }
    let trace = |l: u32| -> (String, String) {
        // The value's origin first (the root its chain of writes ends at); else the first unbounded write that reaches it.
        if let Some(r) = m.root_of(l) {
            return (format!("{:?}", r.0), site_text(image, r.0, r.1, r.2));
        }
        let mut cur = l;
        for _ in 0..64 {
            if let Some(&k) = esc_hit.get(&cur) {
                let e = &m.escapes[k];
                return (format!("{:?}", e.kind), format!("`{}` {}", crate::hier::proc_label(image, ProcId(e.proc)), line_of(image, e.proc, e.pc)));
            }
            let w = m.why[cur as usize];
            if w == crate::model::NOPROV {
                break;
            }
            if w & crate::model::ROOT != 0 {
                let r = m.roots[(w & !crate::model::ROOT) as usize];
                return (format!("{:?}", r.0), site_text(image, r.0, r.1, r.2));
            }
            cur = w;
        }
        ("no recorded source".to_string(), "-".to_string())
    };
    let mut causes: HashMap<String, usize> = HashMap::new();
    let mut sites: HashMap<(String, String), usize> = HashMap::new();
    let mut csites: HashMap<(String, String), usize> = HashMap::new();
    for (i, l) in m.locs.iter().enumerate() {
        if !RUN_CATEGORIES.contains(&category(*l)) || Class::of(m.vals[i]) != Class::Unknown {
            continue;
        }
        let (c, site) = trace(i as u32);
        *causes.entry(c.clone()).or_default() += 1;
        if matches!(category(*l), "type fields" | "params") {
            *csites.entry((c.clone(), site.clone())).or_default() += 1;
        }
        *sites.entry((c, site)).or_default() += 1;
    }
    let mut causes: Vec<(String, usize)> = causes.into_iter().collect();
    causes.sort_by(|a, b| b.1.cmp(&a.1));
    let mut sv: Vec<_> = sites.into_iter().collect();
    sv.sort_by(|a, b| b.1.cmp(&a.1));
    let cause_sites = sv.into_iter().take(15).map(|((c, s), n)| (c, s, n)).collect();
    let mut cv: Vec<_> = csites.into_iter().collect();
    cv.sort_by(|a, b| b.1.cmp(&a.1));
    let contract_sites = cv.into_iter().take(30).map(|((c, s), n)| (c, s, n)).collect();
    let mut le: HashMap<crate::model::ListEsc, u32> = HashMap::new();
    let mut les: Vec<((crate::model::ListEsc, u32, u32), u32)> = m.list_escapes.iter().map(|(k, v)| (*k, *v)).collect();
    for ((w, _, _), n) in &les {
        *le.entry(*w).or_default() += n;
    }
    les.sort_by(|a, b| b.1.cmp(&a.1));
    let list_esc_sites = les
        .iter()
        .take(12)
        .map(|((w, p, pc), n)| (format!("{w:?}"), if (*p as usize) < image.procs.len() { format!("`{}` {}", crate::hier::proc_label(image, ProcId(*p)), line_of(image, *p, *pc)) } else { "-".into() }, *n))
        .collect();
    let mut list_esc: Vec<(String, u32)> = le.into_iter().map(|(w, n)| (format!("{w:?}"), n)).collect();
    list_esc.sort_by(|a, b| b.1.cmp(&a.1));

    // Boot-weighted shares.
    let mut boot = None;
    let mut hot_num = Vec::new();
    if let Some(prof) = prof {
        let w = site_weights(image, prof);
        let sites = Sites::new(events);
        let mut b = Boot::default();
        let mut hot: HashMap<u32, f64> = HashMap::new();
        for ((p, pc), wt) in &w {
            let insn = &image.procs[*p as usize].code[*pc as usize];
            let Some(evs) = sites.by_site.get(&(*p, *pc)) else { continue };
            match insn.opcode {
                0x33 => {
                    b.getvar += wt;
                    if let Some(Event::FieldRead { value, locs, recv }) = evs.iter().rev().find(|e| matches!(e, Event::FieldRead { .. })) {
                        b.field_reads += wt;
                        let c = Class::of(*value);
                        if c.single() {
                            b.field_single += wt;
                        }
                        if c == Class::Num {
                            b.field_num += wt;
                        }
                        if recv.has(OBJ) && recv.obj != ANY && recv.bits & !(OBJ | NULL) == 0 {
                            b.field_known_recv += wt;
                        }
                        if locs.len() == 1 {
                            *hot.entry(locs[0]).or_default() += wt;
                        }
                    } else if let Some(Event::Slot { value, .. }) = evs.iter().find(|e| matches!(e, Event::Slot { write: false, .. })) {
                        b.slot_reads += wt;
                        match Class::of(*value) {
                            Class::Num => {
                                b.slot_num += wt;
                                b.slot_num_null += wt;
                            }
                            Class::NumOrNull => b.slot_num_null += wt,
                            _ => {}
                        }
                    }
                }
                0x34 | 0x35 => {
                    if let Some(Event::FieldWrite { locs, .. }) = evs.iter().rev().find(|e| matches!(e, Event::FieldWrite { .. })) {
                        b.field_writes += wt;
                        if locs.len() == 1 && Class::of(m.vals[locs[0] as usize]).single() {
                            b.field_write_single += wt;
                        }
                        if locs.len() == 1 {
                            *hot.entry(locs[0]).or_default() += wt;
                        }
                    }
                }
                0x3e | 0x3f | 0x40 | 0x41 | 0x42 | 0x39 | 0x3a | 0x3b | 0x3c | 0x45..=0x4e | 0x62..=0x67 => {
                    if let Some(Event::Arith { a, b: bb, .. }) = evs.iter().find(|e| matches!(e, Event::Arith { .. })) {
                        b.arith += wt;
                        let (ca, cb) = (Class::of(*a), Class::of(*bb));
                        if ca == Class::Num && cb == Class::Num {
                            b.arith_num += wt;
                        }
                        if matches!(ca, Class::Num | Class::NumOrNull) && matches!(cb, Class::Num | Class::NumOrNull) {
                            b.arith_num_null += wt;
                        }
                    }
                }
                0x29 | 0x2a => {
                    if let Some(Event::Call { targets, dynamic, host, wide, recv_known, .. }) = evs.iter().find(|e| matches!(e, Event::Call { .. })) {
                        b.calls += wt;
                        if targets.len() == 1 && !host && !dynamic {
                            b.calls_one += wt;
                            if sleep.cannot_sleep(ProcId(targets[0])) {
                                b.calls_nosleep += wt;
                            }
                        }
                        if *dynamic {
                            b.calls_dynamic += wt;
                        }
                        if *wide {
                            b.calls_wide += wt;
                            if *recv_known {
                                b.calls_wide_known += wt;
                            }
                        }
                        if *recv_known {
                            b.calls_known_recv += wt;
                        }
                    }
                }
                _ => {}
            }
        }
        let mut hv: Vec<(u32, f64)> = hot.into_iter().filter(|(l, _)| matches!(m.locs[*l as usize], Loc::Field(_)) && Class::of(m.vals[*l as usize]) == Class::Num).collect();
        hv.sort_by(|a, b| b.1.total_cmp(&a.1));
        hot_num = hv.iter().take(20).map(|(l, w)| (m.loc_label(*l), *w)).collect();
        boot = Some(b);
    }

    // The contract check: declared types the analysis cannot prove, and the types it would declare.
    let mut fields_agree = HashMap::new();
    let mut params_agree = HashMap::new();
    let mut refused = Vec::new();
    if let Some(d) = decls {
        for (i, f) in m.fields.fields.iter().enumerate() {
            if f.is_static {
                continue;
            }
            let owner = crate::hier::type_label(image, f.root);
            let name = image.text(f.name).to_string();
            let v = m.vals[m.field_loc[i] as usize];
            let a = match d.vars.get(&(owner.clone(), name.clone())) {
                Some(decl) => {
                    let a = crate::declared::judge(m, decl, v);
                    if matches!(a, crate::declared::Agree::OtherClass | crate::declared::Agree::OtherKind) {
                        refused.push((format!("{a:?}"), format!("`{owner}/var/{name}`"), decl.clone(), m.hier.show(v, image)));
                    }
                    a
                }
                None => crate::declared::Agree::NotFound,
            };
            *fields_agree.entry(format!("{a:?}")).or_default() += 1;
        }
        let (pc, pbad) = crate::declared::compare_params(m, d);
        params_agree = pc.into_iter().map(|(a, n)| (format!("{a:?}"), n)).collect();
        refused.extend(pbad.into_iter().map(|(a, f, d, v)| (format!("{a:?}"), format!("`{f}`"), d, v)));
    }
    RunStats {
        label: label.to_string(),
        solve_s: m.elapsed,
        analyses: m.analyses,
        escaped_vars: m.escaped_vars,
        cats,
        never_null,
        never_null_init,
        boot,
        causes,
        cause_sites,
        contract_sites,
        list_esc,
        list_esc_sites,
        cells: m.cell_items.len(),
        groups: m.groups.len(),
        fields_agree,
        params_agree,
        refused,
        hot_num,
    }
}

pub fn site_text(image: &ProgramImage, c: Cat, p: u32, pc: u32) -> String {
    match c {
        Cat::BuiltinVar => format!("builtin `{}`", image.text(rustydream_image::StrId(p))),
        Cat::HostParam => format!("params of `{}`", crate::hier::proc_label(image, ProcId(p))),
        _ if (p as usize) < image.procs.len() => format!("`{}` {}", crate::hier::proc_label(image, ProcId(p)), line_of(image, p, pc)),
        _ => "-".into(),
    }
}

/// The report over every run.
pub fn build_runs(runs: &[RunStats]) -> Report {
    let mut md = String::new();
    let mut sum = String::new();
    let pct = |a: f64, b: f64| 100.0 * a / b.max(1e-9);
    let head = |md: &mut String, first: &str| {
        let _ = write!(md, "| {first} |");
        for r in runs {
            let _ = write!(md, " {} |", r.label);
        }
        let _ = writeln!(md, "\n|---|{}", "---:|".repeat(runs.len()));
    };

    let _ = writeln!(md, "### Single kind by category (null allowed)\n");
    head(&mut md, "category");
    for c in RUN_CATEGORIES {
        let _ = write!(md, "| {c} |");
        for r in runs {
            let k = r.cats.get(c).copied().unwrap_or_default();
            let _ = write!(md, " {} ({:.1} %) |", k.single, pct(k.single as f64, k.total as f64));
            let _ = writeln!(sum, "{:>24} {c:>11}: single {:>7} of {:>7} ({:>5.1} %), unknown {:>7}", r.label, k.single, k.total, pct(k.single as f64, k.total as f64), k.unknown);
        }
        let _ = writeln!(md);
    }
    let _ = writeln!(md);
    let _ = writeln!(md, "### Number only, number or null, unknown\n");
    head(&mut md, "category");
    for c in RUN_CATEGORIES {
        let _ = write!(md, "| {c} |");
        for r in runs {
            let k = r.cats.get(c).copied().unwrap_or_default();
            let _ = write!(md, " {} / {} / {} |", k.num, k.num_or_null, k.unknown);
        }
        let _ = writeln!(md);
    }
    let _ = write!(md, "| fields never null (+ null only by default) |");
    for r in runs {
        let _ = write!(md, " {} (+{}) |", r.never_null, r.never_null_init);
    }
    let _ = writeln!(md, "\n");

    let _ = writeln!(md, "### Lists: locations that can hold a followed list, with one element kind, with one class\n");
    head(&mut md, "category");
    for c in RUN_CATEGORIES {
        let _ = write!(md, "| {c} |");
        for r in runs {
            let k = r.cats.get(c).copied().unwrap_or_default();
            let _ = write!(md, " {} / {} / {} |", k.lists, k.lists_one_kind, k.lists_one_class);
        }
        let _ = writeln!(md);
    }
    let _ = write!(md, "| list cells (allocation sites and `args`) |");
    for r in runs {
        let _ = write!(md, " {} |", r.cells);
    }
    let _ = writeln!(md, "\n");

    if runs.iter().any(|r| r.boot.is_some()) {
        let _ = writeln!(md, "### Weighted by the boot profile (M runs, share)\n");
        head(&mut md, "what");
        let rows: [(&str, fn(&Boot) -> (f64, f64)); 12] = [
            ("field reads, single kind", |b| (b.field_single, b.field_reads)),
            ("field reads, number only", |b| (b.field_num, b.field_reads)),
            ("field reads, receiver class known", |b| (b.field_known_recv, b.field_reads)),
            ("local/arg reads, number only", |b| (b.slot_num, b.slot_reads)),
            ("local/arg reads, number or null", |b| (b.slot_num_null, b.slot_reads)),
            ("field writes to one single-kind field", |b| (b.field_write_single, b.field_writes)),
            ("arithmetic, both operands number only", |b| (b.arith_num, b.arith)),
            ("calls with one target", |b| (b.calls_one, b.calls)),
            ("calls with one target that cannot sleep", |b| (b.calls_nosleep, b.calls)),
            ("calls with the receiver class known", |b| (b.calls_known_recv, b.calls)),
            ("calls through a wide group", |b| (b.calls_wide, b.calls)),
            ("dynamic calls", |b| (b.calls_dynamic, b.calls)),
        ];
        for (n, f) in rows {
            let _ = write!(md, "| {n} |");
            for r in runs {
                match &r.boot {
                    Some(b) => {
                        let (a, t) = f(b);
                        let _ = write!(md, " {:.2} ({:.1} %) |", a / 1e6, pct(a, t));
                        let _ = writeln!(sum, "{:>24} {n:>42}: {:>8.2} M ({:>5.1} %)", r.label, a / 1e6, pct(a, t));
                    }
                    None => {
                        let _ = write!(md, " - |");
                    }
                }
            }
            let _ = writeln!(md);
        }
        if let Some(b) = runs.iter().find_map(|r| r.boot) {
            let _ = writeln!(md, "\nTotals: {:.1} M field reads, {:.1} M local/arg reads, {:.1} M arithmetic, {:.1} M calls.", b.field_reads / 1e6, b.slot_reads / 1e6, b.arith / 1e6, b.calls / 1e6);
        }
        let _ = writeln!(md);
    }

    let _ = writeln!(md, "### Runs\n");
    let _ = writeln!(md, "| run | fixpoint s | proc analyses | vars lists escaped | wide groups |\n|---|---:|---:|---|---:|");
    for r in runs {
        let _ = writeln!(md, "| {} | {:.1} | {} | {} | {} |", r.label, r.solve_s, r.analyses, r.escaped_vars, r.groups);
    }
    let _ = writeln!(md);

    for r in runs.iter().filter(|r| r.label.ends_with("+lists")) {
        let _ = writeln!(md, "### Unknowns by cause ({})\n\n| cause | locations |\n|---|---:|", r.label);
        for (c, n) in &r.causes {
            let _ = writeln!(md, "| {c} | {n} |");
        }
        let _ = writeln!(md, "\n| cause | site | locations |\n|---|---|---:|");
        for (c, s, n) in &r.cause_sites {
            let _ = writeln!(md, "| {c} | {s} | {n} |");
        }
        let _ = writeln!(md);
        if !r.contract_sites.is_empty() {
            let _ = writeln!(md, "Unknown type fields and parameters only ({}), by the site their value traces to:\n\n| cause | site | fields and params |\n|---|---|---:|", r.label);
            for (c, s, n) in &r.contract_sites {
                let _ = writeln!(md, "| {c} | {s} | {n} |");
            }
            let _ = writeln!(md);
        }
        let _ = writeln!(md, "Followed lists that stopped being followed ({}), cells by reason: {}\n", r.label, r.list_esc.iter().map(|(w, n)| format!("{w} {n}")).collect::<Vec<_>>().join(", "));
        let _ = writeln!(md, "| reason | site | cells |\n|---|---|---:|");
        for (w, s, n) in &r.list_esc_sites {
            let _ = writeln!(md, "| {w} | {s} | {n} |");
        }
        let _ = writeln!(md);
        if !r.hot_num.is_empty() {
            let _ = writeln!(md, "Hot number-only fields ({}): {}\n", r.label, r.hot_num.iter().take(12).map(|(l, w)| format!("`{l}` {:.2} M", w / 1e6)).collect::<Vec<_>>().join(", "));
        }
    }

    // The contract check.
    let _ = writeln!(md, "### Contract check: declared types against what the analysis proves\n");
    let order = [
        crate::declared::Agree::Agrees,
        crate::declared::Agree::OtherClass,
        crate::declared::Agree::OtherKind,
        crate::declared::Agree::Unknown,
        crate::declared::Agree::UntypedSingle,
        crate::declared::Agree::UntypedMixed,
        crate::declared::Agree::NotFound,
    ];
    head(&mut md, "fields / params");
    for a in order {
        let _ = write!(md, "| {a:?} |");
        for r in runs {
            let _ = write!(md, " {} / {} |", r.fields_agree.get(&format!("{a:?}")).copied().unwrap_or(0), r.params_agree.get(&format!("{a:?}")).copied().unwrap_or(0));
        }
        let _ = writeln!(md);
    }
    let _ = write!(md, "| declarable with the proven type (fields / params / lists with one element kind) |");
    for r in runs {
        let f = r.cats.get("type fields").copied().unwrap_or_default();
        let p = r.cats.get("params").copied().unwrap_or_default();
        let _ = write!(md, " {} / {} / {} |", f.declarable, p.declarable, f.lists_one_kind + p.lists_one_kind);
    }
    let _ = writeln!(md, "\n");
    for r in runs.iter().filter(|r| r.label.ends_with("+lists")) {
        let _ = writeln!(md, "Declarations refused ({}, {} in all; first 25):\n\n| how | declared at | declared | proven |\n|---|---|---|---|", r.label, r.refused.len());
        for (a, f, d, v) in r.refused.iter().take(25) {
            let _ = writeln!(md, "| {a} | {f} | `{d}` | {v} |");
        }
        let _ = writeln!(md);
    }

    Report { markdown: md, summary: sum }
}

fn escape_name(m: &Model, e: &crate::model::Escape) -> Option<u32> {
    let insn = m.image.procs[e.proc as usize].code.get(e.pc as usize)?;
    for o in &insn.operands {
        if let rustydream_image::Operand::Var(v) = o {
            let mut c = v;
            while let rustydream_image::VarRef::SetCache(_, b) = c {
                c = b;
            }
            if let rustydream_image::VarRef::Field(n) = c {
                return Some(n.0);
            }
        }
    }
    None
}

/// Single-kind counts per category of one model, and the list escapes (`TYPE_INFER_QUICK`).
pub fn quick(m: &Model) -> String {
    let mut out = String::new();
    let mut totals: HashMap<&str, (usize, usize, usize)> = HashMap::new();
    for (i, l) in m.locs.iter().enumerate() {
        if let Loc::Field(f) = l {
            if m.field_loc[*f as usize] != i as u32 {
                continue;
            }
        }
        let c = category(*l);
        let k = Class::of(m.vals[i]);
        let e = totals.entry(c).or_default();
        e.0 += 1;
        if k.single() {
            e.1 += 1;
        }
        if k == Class::Unknown {
            e.2 += 1;
        }
    }
    let mut keys: Vec<_> = totals.keys().copied().collect();
    keys.sort();
    for c in keys {
        let (t, s, u) = totals[c];
        let _ = writeln!(out, "{c:>20}: {t:>7}  single {s:>7} ({:>5.1} %)  unknown {u:>7}", 100.0 * s as f64 / t.max(1) as f64);
    }
    let mut esc: HashMap<crate::model::ListEsc, u32> = HashMap::new();
    for ((w, _, _), n) in &m.list_escapes {
        *esc.entry(*w).or_default() += n;
    }
    let _ = writeln!(out, "list cells escaped: {esc:?}");
    out
}

// A run's statistics as text, one record per line (`kind<TAB>fields...`), so each mode can be solved in its own process.
fn clean(t: &str) -> String {
    t.replace(['\t', '\n'], " ")
}

impl RunStats {
    pub fn to_text(&self) -> String {
        let mut o = String::new();
        let _ = writeln!(o, "run\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", clean(&self.label), self.solve_s, self.analyses, self.escaped_vars, self.never_null, self.never_null_init, self.cells, self.groups);
        for (c, k) in &self.cats {
            let _ = writeln!(o, "cat\t{c}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", k.total, k.single, k.num, k.num_or_null, k.unknown, k.lists, k.lists_one_kind, k.lists_one_class, k.declarable);
        }
        if let Some(b) = &self.boot {
            let v = [
                b.getvar, b.field_reads, b.field_single, b.field_num, b.field_known_recv, b.slot_reads, b.slot_num, b.slot_num_null, b.field_writes, b.field_write_single, b.arith, b.arith_num, b.arith_num_null, b.calls, b.calls_one, b.calls_nosleep, b.calls_dynamic, b.calls_wide, b.calls_wide_known, b.calls_known_recv,
            ];
            let _ = writeln!(o, "boot\t{}", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\t"));
        }
        for (c, n) in &self.causes {
            let _ = writeln!(o, "cause\t{c}\t{n}");
        }
        for (c, s, n) in &self.cause_sites {
            let _ = writeln!(o, "csite\t{c}\t{}\t{n}", clean(s));
        }
        for (c, s, n) in &self.contract_sites {
            let _ = writeln!(o, "ksite\t{c}\t{}\t{n}", clean(s));
        }
        for (c, n) in &self.list_esc {
            let _ = writeln!(o, "lesc\t{c}\t{n}");
        }
        for (c, s, n) in &self.list_esc_sites {
            let _ = writeln!(o, "lsite\t{c}\t{}\t{n}", clean(s));
        }
        for (a, n) in &self.fields_agree {
            let _ = writeln!(o, "fagree\t{a}\t{n}");
        }
        for (a, n) in &self.params_agree {
            let _ = writeln!(o, "pagree\t{a}\t{n}");
        }
        for (a, f, d, v) in &self.refused {
            let _ = writeln!(o, "refused\t{a}\t{}\t{}\t{}", clean(f), clean(d), clean(v));
        }
        for (l, w) in &self.hot_num {
            let _ = writeln!(o, "hot\t{}\t{w}", clean(l));
        }
        o
    }

    pub fn from_text(t: &str) -> Option<RunStats> {
        let mut r = RunStats {
            label: String::new(),
            solve_s: 0.0,
            analyses: 0,
            escaped_vars: false,
            cats: HashMap::new(),
            never_null: 0,
            never_null_init: 0,
            boot: None,
            causes: vec![],
            cause_sites: vec![],
            contract_sites: vec![],
            list_esc: vec![],
            list_esc_sites: vec![],
            cells: 0,
            groups: 0,
            fields_agree: HashMap::new(),
            params_agree: HashMap::new(),
            refused: vec![],
            hot_num: vec![],
        };
        let n = |s: &str| s.parse::<usize>().ok();
        for line in t.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f[0] {
                "run" => {
                    r.label = f[1].to_string();
                    r.solve_s = f[2].parse().ok()?;
                    r.analyses = f[3].parse().ok()?;
                    r.escaped_vars = f[4] == "true";
                    r.never_null = n(f[5])?;
                    r.never_null_init = n(f[6])?;
                    r.cells = n(f[7])?;
                    r.groups = n(f[8])?;
                }
                "cat" => {
                    let c = *RUN_CATEGORIES.iter().find(|c| **c == f[1])?;
                    r.cats.insert(
                        c,
                        CatCounts { total: n(f[2])?, single: n(f[3])?, num: n(f[4])?, num_or_null: n(f[5])?, unknown: n(f[6])?, lists: n(f[7])?, lists_one_kind: n(f[8])?, lists_one_class: n(f[9])?, declarable: n(f[10])? },
                    );
                }
                "boot" => {
                    let v: Vec<f64> = f[1..].iter().filter_map(|x| x.parse().ok()).collect();
                    if v.len() != 20 {
                        return None;
                    }
                    r.boot = Some(Boot {
                        getvar: v[0],
                        field_reads: v[1],
                        field_single: v[2],
                        field_num: v[3],
                        field_known_recv: v[4],
                        slot_reads: v[5],
                        slot_num: v[6],
                        slot_num_null: v[7],
                        field_writes: v[8],
                        field_write_single: v[9],
                        arith: v[10],
                        arith_num: v[11],
                        arith_num_null: v[12],
                        calls: v[13],
                        calls_one: v[14],
                        calls_nosleep: v[15],
                        calls_dynamic: v[16],
                        calls_wide: v[17],
                        calls_wide_known: v[18],
                        calls_known_recv: v[19],
                    });
                }
                "cause" => r.causes.push((f[1].to_string(), n(f[2])?)),
                "csite" => r.cause_sites.push((f[1].to_string(), f[2].to_string(), n(f[3])?)),
                "ksite" => r.contract_sites.push((f[1].to_string(), f[2].to_string(), n(f[3])?)),
                "lesc" => r.list_esc.push((f[1].to_string(), f[2].parse().ok()?)),
                "lsite" => r.list_esc_sites.push((f[1].to_string(), f[2].to_string(), f[3].parse().ok()?)),
                "fagree" => {
                    r.fields_agree.insert(f[1].to_string(), n(f[2])?);
                }
                "pagree" => {
                    r.params_agree.insert(f[1].to_string(), n(f[2])?);
                }
                "refused" => r.refused.push((f[1].to_string(), f[2].to_string(), f[3].to_string(), f[4].to_string())),
                "hot" => r.hot_num.push((f[1].to_string(), f[2].parse().ok()?)),
                _ => {}
            }
        }
        r.causes.sort_by(|a, b| b.1.cmp(&a.1));
        r.list_esc.sort_by(|a, b| b.1.cmp(&a.1));
        Some(r)
    }
}

/// Every by-name write site (`D.vars[k] = v` with a name the analysis cannot prove a literal, a store into a list that may be
/// a `vars` list, a computed `global.vars` name), with its receiver, the value it writes and where its name came from: the
/// sites a game change has to bound (`TYPE_INFER_BYNAME=<file>`).
pub fn byname_sites(m: &Model) -> String {
    use std::fmt::Write as _;
    let mut rows: Vec<(String, String)> = Vec::new();
    for (i, e) in m.escapes.iter().enumerate() {
        if !matches!(e.kind, EscKind::VarsByName | EscKind::UntrackedListByName | EscKind::GlobalVarsByName | EscKind::VarsByLiteralName | EscKind::DynamicCall) {
            continue;
        }
        let site = format!("`{}` {}", crate::hier::proc_label(m.image, ProcId(e.proc)), line_of(m.image, e.proc, e.pc));
        let key = match m.esc_key.get(&i).and_then(|&k| m.prov_root(k)) {
            Some((c, p, pc)) => format!("{c:?} at {}", site_text(m.image, c, p, pc)),
            None => "no recorded source".into(),
        };
        let class = if e.class == crate::lattice::ANY { "any".to_string() } else { crate::hier::type_label(m.image, e.class) };
        // The escape's ordinal (the order the fixpoint first met it) leads the row: the first ones are what the others grew from.
        rows.push((site.clone(), format!("{:?}\t{site}\trecv {class}\tvalue {}\tname from {key}\t#{i}\tfirst {}", e.kind, m.hier.show(e.value, m.image), m.hier.show(e.first, m.image))));
    }
    rows.sort();
    let mut out = String::new();
    for &(p, pc, v) in m.vars_escapes.iter() {
        if p == u32::MAX {
            let _ = writeln!(out, "VarsListEscape\tinto {}\t{}", m.loc_label(pc), m.hier.show(v, m.image));
        } else {
            let _ = writeln!(out, "VarsListEscape\t`{}` {}\t{}", crate::hier::proc_label(m.image, ProcId(p)), line_of(m.image, p, pc), m.hier.show(v, m.image));
        }
    }
    for &(l, p, pc) in m.vars_first.iter() {
        let at = if p == u32::MAX { String::from("(seed)") } else { format!("`{}` {}", crate::hier::proc_label(m.image, ProcId(p)), line_of(m.image, p, pc)) };
        let _ = writeln!(out, "VarsFirst\t{}\t{}", m.loc_label(l), at);
    }
    for (_, r) in rows {
        let _ = writeln!(out, "{r}");
    }
    out
}
