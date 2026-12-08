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

#[allow(clippy::too_many_arguments)]
pub fn build(today: &Model, limited: &Model, events: &[(u32, u32, Event)], prof: Option<&Profile>, sleep: &rustydream_aot_gen::sleep::Analysis, solve_s: (f64, f64), limited_events: &[(u32, u32, Event)]) -> Report {
    let image = today.image;
    let mut md = String::new();
    let mut sum = String::new();
    let h = &today.hier;

    // ---- counts
    let mut counts: HashMap<(&str, Class), usize> = HashMap::new();
    let mut lcounts: HashMap<(&str, Class), usize> = HashMap::new();
    let mut totals: HashMap<&str, usize> = HashMap::new();
    for (i, l) in today.locs.iter().enumerate() {
        if let Loc::Field(f) = l {
            if today.field_loc[*f as usize] != i as u32 {
                continue; // a `var/global` field: counted as its global
            }
        }
        if matches!(l, Loc::Sink(..)) {
            continue; // the analysis's own shared call slots, not program locations
        }
        let c = category(*l);
        *counts.entry((c, Class::of(today.vals[i]))).or_default() += 1;
        *lcounts.entry((c, Class::of(limited.vals[i]))).or_default() += 1;
        *totals.entry(c).or_default() += 1;
    }
    let _ = writeln!(md, "### Locations by kind (today: no game change)\n");
    let _ = write!(md, "| kind |");
    for c in CATEGORIES {
        let _ = write!(md, " {c} |");
    }
    let _ = writeln!(md, "\n|---|{}", "---:|".repeat(CATEGORIES.len()));
    for k in Class::ALL {
        let _ = write!(md, "| {} |", k.name());
        for c in CATEGORIES {
            let _ = write!(md, " {} |", counts.get(&(c, k)).copied().unwrap_or(0));
        }
        let _ = writeln!(md);
    }
    let _ = write!(md, "| **total** |");
    for c in CATEGORIES {
        let _ = write!(md, " {} |", totals.get(c).copied().unwrap_or(0));
    }
    let _ = writeln!(md, "\n");
    let single = |cs: &HashMap<(&str, Class), usize>, c: &str| -> usize { Class::ALL.iter().filter(|k| k.single()).map(|k| cs.get(&(c, *k)).copied().unwrap_or(0)).sum() };
    let unknown = |cs: &HashMap<(&str, Class), usize>, c: &str| -> usize { cs.get(&(c, Class::Unknown)).copied().unwrap_or(0) };
    let _ = writeln!(md, "Single kind (one kind of value, null allowed), today and with the by-name sites limited (section 6):\n");
    let _ = writeln!(md, "| category | locations | single today | single limited | unknown today | unknown limited |\n|---|---:|---:|---:|---:|---:|");
    for c in CATEGORIES {
        let t = totals.get(c).copied().unwrap_or(0);
        let _ = writeln!(
            md,
            "| {c} | {t} | {} ({:.1} %) | {} ({:.1} %) | {} | {} |",
            single(&counts, c),
            100.0 * single(&counts, c) as f64 / t.max(1) as f64,
            single(&lcounts, c),
            100.0 * single(&lcounts, c) as f64 / t.max(1) as f64,
            unknown(&counts, c),
            unknown(&lcounts, c)
        );
        let _ = writeln!(sum, "{c:>14}: {t:>7} locations, single today {:>7} ({:>5.1} %), limited {:>7} ({:>5.1} %), unknown {:>7} / {:>7}", single(&counts, c), 100.0 * single(&counts, c) as f64 / t.max(1) as f64, single(&lcounts, c), 100.0 * single(&lcounts, c) as f64 / t.max(1) as f64, unknown(&counts, c), unknown(&lcounts, c));
    }
    let _ = writeln!(md);

    // Fields never null after construction: no null in the set and no object kind (a deleted object reads as null).
    for (m, which) in [(today, "today"), (limited, "by-name sites limited")] {
        let mut never_null = 0;
        let mut never_null_init = 0;
        let mut nfields = 0;
        for (i, l) in m.locs.iter().enumerate() {
            let Loc::Field(f) = l else { continue };
            if m.field_loc[*f as usize] != i as u32 {
                continue; // a `var/global` field: its global
            }
            nfields += 1;
            let v = m.vals[i];
            if v.bits != 0 && !v.has(NULL) && !v.has(OBJ) {
                never_null += 1;
            }
            // Null only from the initial value: every write is non-null.
            let init_null = m.fields.fields[*f as usize].defaults.iter().all(|(_, c)| matches!(c, rustydream_image::Const::Null | rustydream_image::Const::Hidden(_)));
            if v.has(NULL) && init_null && Class::of(v.without(NULL)).single() {
                never_null_init += 1;
            }
        }
        let _ = writeln!(md, "Null ({which}): of {nfields} fields, {never_null} provably never hold null (no null initial value, no null write, no object kind). {never_null_init} more are one kind or null where the null is only the declared default (null after construction only if no constructor write runs first; telling those apart needs the constructor order, section 7).\n");
        let _ = writeln!(sum, "never null ({which}): {never_null} of {nfields} fields; one kind or null with null only from the default: {never_null_init}");
    }

    // ---- unknowns by cause
    let _ = writeln!(md, "### Where unknowns come from (today)\n");
    unknown_sources(today, &mut md);
    let _ = writeln!(md, "### Where unknowns come from (by-name sites limited)\n");
    unknown_sources(limited, &mut md);

    // ---- escape sites
    let mut kinds: HashMap<EscKind, usize> = HashMap::new();
    for e in &today.escapes {
        *kinds.entry(e.kind).or_default() += 1;
    }
    let _ = writeln!(md, "### Escape sites (by-name writes and dynamic calls)\n\n| kind | sites |\n|---|---:|");
    let mut kv: Vec<_> = kinds.into_iter().collect();
    kv.sort();
    for (k, n) in &kv {
        let _ = writeln!(md, "| {k:?} | {n} |");
        let _ = writeln!(sum, "escape {k:?}: {n} sites");
    }
    let _ = writeln!(md);

    // ---- boot-weighted shares
    let mut hot_w: HashMap<u32, f64> = HashMap::new();
    let mut site_w: HashMap<(u32, u32), f64> = HashMap::new();
    if let Some(prof) = prof {
        let w = site_weights(image, prof);
        site_w = w.clone();
        let sites = Sites::new(events);
        let lsites = Sites::new(limited_events);
        let mut field_reads = [0.0f64; 4]; // all, single, num-only, unknown
        let mut field_writes = [0.0f64; 4];
        let mut lfield_reads = [0.0f64; 2];
        let mut getvar_total = 0.0;
        let mut setvar_total = 0.0;
        let mut slot_reads = [0.0f64; 3]; // all, num-only, num|null
        let mut arith = [0.0f64; 3]; // all, both num-only, both num-or-null
        let mut calls = [0.0f64; 4]; // all, single target, single target that cannot sleep, dynamic
        let mut hot_fields: HashMap<u32, f64> = HashMap::new();
        for ((p, pc), wt) in &w {
            let insn = &image.procs[*p as usize].code[*pc as usize];
            let evs = sites.by_site.get(&(*p, *pc));
            match insn.opcode {
                0x33 => {
                    getvar_total += wt;
                    if let Some(evs) = evs {
                        if let Some(Event::FieldRead { value, locs, .. }) = evs.iter().rev().find(|e| matches!(e, Event::FieldRead { .. })) {
                            field_reads[0] += wt;
                            let c = Class::of(*value);
                            if c.single() {
                                field_reads[1] += wt;
                            }
                            if matches!(c, Class::Num) {
                                field_reads[2] += wt;
                            }
                            if c == Class::Unknown {
                                field_reads[3] += wt;
                            }
                            if locs.len() == 1 {
                                *hot_fields.entry(locs[0]).or_default() += wt;
                            }
                            if let Some(le) = lsites.by_site.get(&(*p, *pc)) {
                                if let Some(Event::FieldRead { value, .. }) = le.iter().rev().find(|e| matches!(e, Event::FieldRead { .. })) {
                                    lfield_reads[0] += wt;
                                    if Class::of(*value).single() {
                                        lfield_reads[1] += wt;
                                    }
                                }
                            }
                        } else if let Some(Event::Slot { value, .. }) = evs.iter().find(|e| matches!(e, Event::Slot { write: false, .. })) {
                            slot_reads[0] += wt;
                            match Class::of(*value) {
                                Class::Num => {
                                    slot_reads[1] += wt;
                                    slot_reads[2] += wt;
                                }
                                Class::NumOrNull => slot_reads[2] += wt,
                                _ => {}
                            }
                        }
                    }
                }
                0x34 | 0x35 => {
                    setvar_total += wt;
                    if let Some(evs) = evs {
                        if let Some(Event::FieldWrite { locs, .. }) = evs.iter().rev().find(|e| matches!(e, Event::FieldWrite { .. })) {
                            field_writes[0] += wt;
                            let target: AVal = locs.iter().fold(AVal::BOT, |a, l| h.join(a, today.vals[*l as usize]));
                            let c = Class::of(target);
                            if c.single() && locs.len() == 1 {
                                field_writes[1] += wt;
                            }
                            if matches!(c, Class::Num) && locs.len() == 1 {
                                field_writes[2] += wt;
                            }
                            if c == Class::Unknown {
                                field_writes[3] += wt;
                            }
                            if locs.len() == 1 {
                                *hot_fields.entry(locs[0]).or_default() += wt;
                            }
                        }
                    }
                }
                0x3e | 0x3f | 0x40 | 0x41 | 0x42 | 0x39 | 0x3a | 0x3b | 0x3c | 0x45..=0x4e | 0x62..=0x67 => {
                    if let Some(evs) = evs {
                        if let Some(Event::Arith { a, b, .. }) = evs.iter().find(|e| matches!(e, Event::Arith { .. })) {
                            arith[0] += wt;
                            let (ca, cb) = (Class::of(*a), Class::of(*b));
                            if ca == Class::Num && cb == Class::Num {
                                arith[1] += wt;
                            }
                            if matches!(ca, Class::Num | Class::NumOrNull) && matches!(cb, Class::Num | Class::NumOrNull) {
                                arith[2] += wt;
                            }
                        }
                    }
                }
                0x29 | 0x2a => {
                    if let Some(evs) = evs {
                        if let Some(Event::Call { targets, dynamic, host }) = evs.iter().find(|e| matches!(e, Event::Call { .. })) {
                            calls[0] += wt;
                            if targets.len() == 1 && !host && !dynamic {
                                calls[1] += wt;
                                if sleep.cannot_sleep(ProcId(targets[0])) {
                                    calls[2] += wt;
                                }
                            }
                            if *dynamic {
                                calls[3] += wt;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let pct = |a: f64, b: f64| 100.0 * a / b.max(1.0);
        let m_ = |x: f64| x / 1e6;
        let _ = writeln!(md, "### Weighted by the boot profile\n");
        let _ = writeln!(md, "Profile: {} procs matched to this image, {} not; {:.0} M sampled instructions in all.\n", prof.matched, prof.unmatched, m_(prof.total_samples));
        let _ = writeln!(md, "| what | runs (M) | share |\n|---|---:|---:|");
        let rows = [
            ("GetVar (all)", getvar_total, getvar_total),
            ("GetVar of a field", field_reads[0], getvar_total),
            ("field read, single kind (null allowed)", field_reads[1], field_reads[0]),
            ("field read, number only", field_reads[2], field_reads[0]),
            ("field read, unknown", field_reads[3], field_reads[0]),
            ("field read, single kind, by-name sites limited", lfield_reads[1], lfield_reads[0]),
            ("GetVar of a local/arg", slot_reads[0], getvar_total),
            ("local/arg read, number only (check provably unnecessary)", slot_reads[1], slot_reads[0]),
            ("local/arg read, number or null", slot_reads[2], slot_reads[0]),
            ("SetVar (all)", setvar_total, setvar_total),
            ("SetVar of a field", field_writes[0], setvar_total),
            ("field write to one single-kind field", field_writes[1], field_writes[0]),
            ("field write to one number-only field", field_writes[2], field_writes[0]),
            ("field write, target unknown", field_writes[3], field_writes[0]),
            ("arithmetic/comparison operands", arith[0], arith[0]),
            ("both operands number only", arith[1], arith[0]),
            ("both operands number or null", arith[2], arith[0]),
            ("method calls (Call)", calls[0], calls[0]),
            ("one possible target (devirtualisable)", calls[1], calls[0]),
            ("one target that cannot sleep", calls[2], calls[0]),
            ("dynamic", calls[3], calls[0]),
        ];
        for (n, a, b) in rows {
            let _ = writeln!(md, "| {n} | {:.1} | {:.1} % |", m_(a), pct(a, b));
            let _ = writeln!(sum, "{n:>58}: {:>8.1} M  {:>5.1} %", m_(a), pct(a, b));
        }
        let _ = writeln!(md);

        // Hot number-only fields, today and with the by-name sites limited.
        for (m, which) in [(today, "today"), (limited, "by-name sites limited")] {
            let mut hot: Vec<(u32, f64)> = hot_fields.iter().map(|(l, w)| (*l, *w)).filter(|(l, _)| matches!(m.locs[*l as usize], Loc::Field(_)) && Class::of(m.vals[*l as usize]) == Class::Num).collect();
            hot.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let _ = writeln!(md, "### 20 hot fields proven number only ({which}; {} in all)\n\n| field | boot reads+writes (M) | set |\n|---|---:|---|", hot.len());
            for (l, wt) in hot.iter().take(20) {
                let _ = writeln!(md, "| `{}` | {:.2} | {} |", m.loc_label(*l), m_(*wt), h.show(m.vals[*l as usize], image));
            }
            let _ = writeln!(md);
        }
        hot_w = hot_fields;
    }

    // ---- tainted fields: single when the by-name sites are limited, not today
    let mut tainted: Vec<u32> = Vec::new();
    for (i, l) in today.locs.iter().enumerate() {
        if matches!(l, Loc::Field(_)) && Class::of(limited.vals[i]).single() && !Class::of(today.vals[i]).single() {
            tainted.push(i as u32);
        }
    }
    tainted.sort_by(|a, b| hot_w.get(b).copied().unwrap_or(0.0).total_cmp(&hot_w.get(a).copied().unwrap_or(0.0)));
    let _ = writeln!(md, "### Fields that look single-typed but are tainted ({} in all; the 20 hottest in the boot)\n", tainted.len());
    let _ = writeln!(md, "| field | without the by-name sites | today | tainting site |\n|---|---|---|---|");
    for &l in tainted.iter().take(20) {
        let site = taint_site(today, l);
        let _ = writeln!(md, "| `{}` | {} | {} | {} |", today.loc_label(l), h.show(limited.vals[l as usize], image), h.show(today.vals[l as usize], image), site);
    }
    let _ = writeln!(md);
    let _ = writeln!(sum, "tainted fields (single only when by-name sites are limited): {}", tainted.len());

    // ---- escape sites ranked by what they taint (direct writes into locations single in the limited run)
    let mut ranked: Vec<(usize, usize, f64)> = Vec::new();
    for (i, e) in today.escapes.iter().enumerate() {
        let locs: Vec<u32> = match e.kind {
            EscKind::VarsByName => today.all_field_locs(e.class).to_vec(),
            EscKind::VarsByLiteralName => today.literal_field_locs(e.class).to_vec(),
            EscKind::GlobalVarsByName => today.global_loc.clone(),
            // Not a by-name write: a constant name through a receiver the analysis lost (counted above, not ranked).
            _ => Vec::new(),
        };
        let mut n = 0;
        for l in locs {
            let lv = limited.vals[l as usize];
            if Class::of(lv).single() && !Class::of(h.join(lv, e.value)).single() {
                n += 1;
            }
        }
        ranked.push((i, n, 0.0));
    }
    for r in ranked.iter_mut() {
        let e = &today.escapes[r.0];
        r.2 = site_w.get(&(e.proc, e.pc)).copied().unwrap_or(0.0);
    }
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)));
    let _ = writeln!(md, "### By-name write sites ranked by the single-kind locations each one taints (then by boot runs)\n");
    let _ = writeln!(md, "| # | kind | site | receiver | value written | locations tainted | boot runs |\n|---:|---|---|---|---|---:|---:|");
    for (k, (i, n, wt)) in ranked.iter().filter(|r| r.1 > 0).enumerate() {
        let e = &today.escapes[*i];
        let _ = writeln!(
            md,
            "| {} | {:?} | `{}` {} | {} | {} | {} | {:.0} |",
            k + 1,
            e.kind,
            crate::hier::proc_label(image, ProcId(e.proc)),
            line_of(image, e.proc, e.pc),
            crate::hier::type_label(image, e.class),
            h.show(e.value, image),
            n,
            wt
        );
    }
    let _ = writeln!(md);

    let _ = writeln!(md, "Fixpoint: today {:.1} s, limited {:.1} s ({} proc analyses today).\n", solve_s.0, solve_s.1, today.analyses);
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

/// The site a tainted location's value came through: the first escape site whose writes reach it.
fn taint_site(m: &Model, l: u32) -> String {
    let image = m.image;
    for e in &m.escapes {
        let hit = match e.kind {
            EscKind::VarsByName => m.all_field_locs(e.class).contains(&l),
            EscKind::VarsByLiteralName => m.literal_field_locs(e.class).contains(&l),
            EscKind::GlobalVarsByName => m.global_loc.contains(&l),
            EscKind::UnknownReceiverWrite => escape_name(m, e).is_some_and(|n| m.field_locs(ANY, n).contains(&l)),
            _ => false,
        };
        if hit {
            return format!("{:?} `{}` {} writes {}", e.kind, crate::hier::proc_label(image, ProcId(e.proc)), line_of(image, e.proc, e.pc), m.hier.show(e.value, image));
        }
    }
    match m.root_of(l) {
        Some((c, p, pc)) if (p as usize) < image.procs.len() => format!("{c:?} via `{}` {}", crate::hier::proc_label(image, ProcId(p)), line_of(image, p, pc)),
        Some((c, ..)) => format!("{c:?}"),
        None => "-".into(),
    }
}

/// Where the unknown locations of `m` come from: by cause, and the 25 sites that reach the most.
fn unknown_sources(m: &Model, md: &mut String) {
    let image = m.image;
    let mut causes: HashMap<Cat, usize> = HashMap::new();
    let mut cause_sites: HashMap<(Cat, u32, u32), usize> = HashMap::new();
    let mut spread_unknown = 0;
    for (i, l) in m.locs.iter().enumerate() {
        if matches!(l, Loc::Builtin(_) | Loc::Sink(..)) {
            continue;
        }
        if Class::of(m.vals[i]) == Class::Unknown {
            if m.spread[i] {
                spread_unknown += 1;
            }
            match m.root_of(i as u32) {
                Some(r) => {
                    *causes.entry(r.0).or_default() += 1;
                    *cause_sites.entry(r).or_default() += 1;
                }
                None => *causes.entry(Cat::Unhandled).or_default() += 1,
            }
        }
    }
    let mut cv: Vec<_> = causes.into_iter().collect();
    cv.sort_by(|a, b| b.1.cmp(&a.1));
    let _ = writeln!(md, "#### Unknown locations by cause\n\n| cause | locations |\n|---|---:|");
    for (c, n) in &cv {
        let _ = writeln!(md, "| {c:?} | {n} |");
    }
    let _ = writeln!(md, "\n{spread_unknown} of the unknown locations also took a write through an unknown receiver (`x.name = v` with `x` of no known class).\n");
    let mut sv: Vec<_> = cause_sites.into_iter().collect();
    sv.sort_by(|a, b| b.1.cmp(&a.1));
    let _ = writeln!(md, "Top 25 single sources of unknowns (locations whose value traces back to the site):\n\n| cause | site | locations |\n|---|---|---:|");
    for ((c, p, pc), n) in sv.iter().take(25) {
        let site = match c {
            Cat::BuiltinVar => format!("builtin `{}`", image.text(rustydream_image::StrId(*p))),
            Cat::HostParam => format!("params of `{}`", crate::hier::proc_label(image, ProcId(*p))),
            _ if (*p as usize) < image.procs.len() => format!("`{}` {}", crate::hier::proc_label(image, ProcId(*p)), line_of(image, *p, *pc)),
            _ => "-".into(),
        };
        let _ = writeln!(md, "| {c:?} | {site} | {n} |");
    }
    let _ = writeln!(md);

}
