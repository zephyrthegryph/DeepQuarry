//! The runtime census: every runtime error of a run grouped by what failed (the opcode or built-in at the failing
//! instruction) and the shape of its message (paths, quoted texts and numbers folded), not by the DM proc that hit it.
//! Thousands of error sites are a few dozen host or interpreter differences; this table names them, largest first.
//!
//! The boot report prints two tables: the errors raised before the first test (the cut is the first call of
//! `BVM_CENSUS_AT`, default `unit_test_boot_gate`, the boot gate's own count) and those of the whole run.

use std::collections::{BTreeMap, HashMap};

use rustydream_image::{ProcId, ProgramImage};

/// One group: `(opcode name, folded message)`, its count, how many of those a `try` caught, the distinct sites, and the
/// largest site as a sample (`proc pc <- caller: message`).
#[derive(Clone, Debug)]
pub struct Group {
    pub op: &'static str,
    pub shape: String,
    pub count: u64,
    pub caught: u64,
    pub sites: usize,
    pub sample: String,
    sample_count: u64,
}

type Sites = BTreeMap<(u32, usize, u32, String), u64>;

/// Fold the variable parts of a message: a type or proc path keeps only its last `var/x` or `proc/x` part, quoted texts
/// and numbers become placeholders. Only the first line is kept, at most 160 bytes.
pub fn shape(message: &str) -> String {
    let line = message.lines().next().unwrap_or("");
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            // A quoted text (to the closing quote on the line).
            let end = b[i + 1..].iter().position(|&x| x == b'"').map_or(b.len(), |k| i + 1 + k + 1);
            out.push_str("\"…\"");
            i = end;
            continue;
        }
        if c == b'/' && b.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic() || *x == b'_') && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'/') {
                i += 1;
            }
            let path = &line[start..i];
            let kept = ["/var/", "/proc/", "/verb/"].iter().find_map(|k| path.rfind(k).map(|at| &path[at..]));
            match kept {
                Some(tail) => {
                    out.push_str("<path>");
                    out.push_str(tail);
                }
                None => out.push_str("<path>"),
            }
            continue;
        }
        if c.is_ascii_digit() && (i == 0 || !(b[i - 1].is_ascii_alphabetic() || b[i - 1] == b'_')) {
            if c == b'0' && b.get(i + 1) == Some(&b'x') {
                i += 2;
                while i < b.len() && b[i].is_ascii_hexdigit() {
                    i += 1;
                }
            }
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b'e' || b[i] == b'-' || b[i] == b'+') {
                i += 1;
            }
            out.push('N');
            continue;
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    if out.len() > 160 {
        let mut cut = 160;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push('…');
    }
    out
}

/// Group `errors` (sites from [`rustydream_bvm::Counters::errors`]); `caught` are the sites a `try` caught.
pub fn group(image: &ProgramImage, errors: &Sites, caught: &Sites, label: impl Fn(ProcId) -> String) -> Vec<Group> {
    let mut groups: HashMap<(&'static str, String), Group> = HashMap::new();
    for ((p, pc, caller, msg), n) in errors {
        let opcode = image.procs.get(*p as usize).and_then(|d| d.code.get(*pc)).map_or(0, |i| i.opcode);
        let op = rustydream_bvm::ops::lookup(opcode).map_or("?", |r| r.name);
        let s = shape(msg);
        let g = groups.entry((op, s.clone())).or_insert_with(|| Group { op, shape: s, count: 0, caught: 0, sites: 0, sample: String::new(), sample_count: 0 });
        g.count += n;
        g.caught += caught.get(&(*p, *pc, *caller, msg.clone())).copied().unwrap_or(0).min(*n);
        g.sites += 1;
        if *n > g.sample_count {
            g.sample_count = *n;
            let c = if *caller == u32::MAX { "-".to_string() } else { label(ProcId(*caller)) };
            g.sample = format!("{} pc {pc} <- {c}: {}", label(ProcId(*p)), msg.lines().next().unwrap_or(""));
        }
    }
    let mut v: Vec<Group> = groups.into_values().collect();
    v.sort_by(|a, b| b.count.cmp(&a.count).then(a.op.cmp(b.op)).then(a.shape.cmp(&b.shape)));
    v
}

/// Print a census table under `title` (every group, largest first; the sample cut at 300 bytes).
pub fn print(title: &str, groups: &[Group]) {
    let total: u64 = groups.iter().map(|g| g.count).sum();
    let caught: u64 = groups.iter().map(|g| g.caught).sum();
    eprintln!("[census] {title}: {total} runtime errors ({caught} caught by a try) in {} groups (opcode | folded message):", groups.len());
    for (i, g) in groups.iter().enumerate() {
        let mut sample = g.sample.clone();
        if sample.len() > 300 {
            let mut cut = 300;
            while !sample.is_char_boundary(cut) {
                cut -= 1;
            }
            sample.truncate(cut);
        }
        eprintln!("[census] {:>3}. {:>7} x {} | {} ({} sites, {} caught)", i + 1, g.count, g.op, g.shape, g.sites, g.caught);
        eprintln!("[census]        sample: {sample}");
    }
}

#[cfg(test)]
mod tests {
    use super::shape;

    #[test]
    fn folds_paths_texts_numbers() {
        assert_eq!(
            shape("undefined variable /obj/structure/closet/crate/var/welded_at_start"),
            "undefined variable <path>/var/welded_at_start"
        );
        assert_eq!(shape("type mismatch: \"exposed\" + null"), "type mismatch: \"…\" + null");
        assert_eq!(shape("host: built-in IconBlend (0x119) is not implemented"), "host: built-in IconBlend (N) is not implemented");
        assert_eq!(shape("bad index 12 of /list"), "bad index N of <path>");
        assert_eq!(shape("undefined proc: object.temperature limits()"), "undefined proc: object.temperature limits()");
    }
}
