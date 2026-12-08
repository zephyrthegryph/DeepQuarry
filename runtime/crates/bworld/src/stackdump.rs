//! Writes the boot profile's windows (`BVM_PROFILE=1` with `BVM_PROFILE_STACKS=<dir>`; bvm `stackprof.rs`,
//! `runtime/docs/boot_profile.md`, analysis `runtime/tools/boot_profile.py`).
//!
//! A window ends at each `System X initialized in` line (and at the end of the run, `zz-end`). Per window, in `<dir>`:
//! - `NN-<name>.stacks.tsv`: `est_ns  samples  atom_type  frames` (frames outermost first, `;`-joined proc ids, `>` where a
//!   synchronous nested call starts, the leaf last: `op:<name>` for an instruction of the generic path, `fast:<name>` for one run by its
//!   decoded form). `est_ns` is the instruction's own time (nested calls taken out) times 64.
//! - `NN-<name>.host.tsv`: every host-class opcode run, timed: `opcode  name  own_ns  calls  all_ns`.
//! - `NN-<name>.calls.tsv`: calls by proc id in the window (frames pushed).
//! - `NN-<name>.generic.tsv`: instructions of the generic path by opcode: `opcode  name  runs`.
//! - `NN-<name>.ext.tsv`: Verdigris and rust-g calls by function: `function  calls  convert_ns  call_ns`.
//! - `NN-<name>.objects.tsv` (windows named in `BVM_PROFILE_CENSUS`, default `Atoms`): live objects by type.
//!
//! `procs.tsv` (once): `id  label  file  line`; `windows.tsv`: `NN  name  wall_s (since the last window)  at_s (since start)`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::Instant;

use rustydream_bvm::stackprof::{LEAF, LEAF_FAST, NEST, NO_TYPE};
use rustydream_image::ProcId;

use crate::run::Runner;
use crate::world::Kind;

thread_local! {
    /// Native library calls by function: (calls, ns converting arguments and the result, ns inside the call). Filled while the
    /// boot profile is on (`ext.rs`).
    pub static EXT_PROF: std::cell::RefCell<Option<HashMap<String, (u64, u64, u64)>>> = const { std::cell::RefCell::new(None) };
    static LAST: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Start native-call accounting when the boot profile is on.
pub fn enable_ext() {
    EXT_PROF.with(|e| *e.borrow_mut() = Some(HashMap::new()));
}

/// Start the next window's wall clock now (`PROFILE_CLEAR`: what came before is dropped).
pub fn restart_window_clock() {
    LAST.with(|l| l.set(Some(Instant::now())));
    EXT_PROF.with(|e| {
        if let Some(m) = e.borrow_mut().as_mut() {
            m.clear();
        }
    });
}

/// Whether native calls are being accounted.
pub fn ext_on() -> bool {
    EXT_PROF.with(|e| e.borrow().is_some())
}

/// Account one native call.
pub fn note_ext(name: &str, convert_ns: u64, call_ns: u64) {
    EXT_PROF.with(|e| {
        if let Some(m) = e.borrow_mut().as_mut() {
            let r = m.entry(name.to_string()).or_insert((0, 0, 0));
            r.0 += 1;
            r.1 += convert_ns;
            r.2 += call_ns;
        }
    });
}

fn op_name(op: u32) -> &'static str {
    rustydream_bvm::ops::lookup(op).map_or("?", |r| r.name)
}

impl Runner {
    /// Write the window that the init line of `name` closes (or the end of the run).
    pub fn dump_stack_window(&mut self, name: &str) {
        let Some(sp) = self.vm.stackprof.as_mut() else {
            return;
        };
        let dir = sp.dir.clone();
        let (stacks, host, generic) = sp.take_window();
        let n = sp.windows;
        let mut calls: Vec<(u32, u64)> = Vec::new();
        for (p, c) in &self.vm.counters.proc_calls {
            let before = sp.last_calls.insert(*p, *c).unwrap_or(0);
            if *c > before {
                calls.push((*p, c - before));
            }
        }
        let now = Instant::now();
        let wall = now
            .duration_since(
                LAST.with(|l| l.replace(Some(now)))
                    .unwrap_or_else(crate::run::epoch),
            )
            .as_secs_f64();
        let at = crate::run::epoch().elapsed().as_secs_f64();
        let safe: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let base = format!("{dir}/{n:03}-{safe}");
        let image = self.world.image.clone();
        if n == 1 {
            let mut s = String::new();
            let labels: Vec<String> = (0..image.procs.len())
                .map(|i| self.world.proc_label(ProcId(i as u32)))
                .collect();
            let mut seen: HashMap<&str, u32> = HashMap::new();
            for l in &labels {
                *seen.entry(l.as_str()).or_insert(0) += 1;
            }
            for (i, d) in image.procs.iter().enumerate() {
                let (file, line) = d
                    .source
                    .map_or((String::new(), 0), |l| (image.text(l.file), l.line));
                // Two definitions under one path (an override in another file) are told apart by id.
                let label = if seen[labels[i].as_str()] > 1 {
                    format!("{} #{i}", labels[i])
                } else {
                    labels[i].clone()
                };
                let _ = writeln!(s, "{i}\t{label}\t{file}\t{line}");
            }
            let _ = std::fs::write(format!("{dir}/procs.tsv"), s);
        }
        {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(format!("{dir}/windows.tsv"))
            {
                let _ = writeln!(f, "{n:03}\t{name}\t{wall:.3}\t{at:.3}");
            }
        }
        let mut s = String::with_capacity(stacks.len() * 64);
        for (key, (ns, samples)) in &stacks {
            let (frames, atom) = key.split_at(key.len() - 1);
            let atom = if atom[0] == NO_TYPE {
                "-".to_string()
            } else {
                image.text(image.types[atom[0] as usize].path)
            };
            let _ = write!(s, "{ns}\t{samples}\t{atom}\t");
            for (i, f) in frames.iter().enumerate() {
                if i > 0 && frames[i - 1] != NEST && *f != NEST {
                    s.push(';');
                }
                match *f {
                    NEST => s.push('>'),
                    x if x & 0xC000_0000 == LEAF_FAST => {
                        let _ = write!(s, "fast:{}", op_name(x & !LEAF_FAST));
                    }
                    x if x & 0xC000_0000 == LEAF => {
                        let _ = write!(s, "op:{}", op_name(x & !LEAF));
                    }
                    x => {
                        let _ = write!(s, "{x}");
                    }
                }
            }
            s.push('\n');
        }
        let _ = std::fs::write(format!("{base}.stacks.tsv"), s);
        let mut s = String::new();
        for (op, (own, calls, all)) in host.iter().enumerate().filter(|e| e.1 .1 > 0) {
            let _ = writeln!(s, "{op:#x}\t{}\t{own}\t{calls}\t{all}", op_name(op as u32));
        }
        let _ = std::fs::write(format!("{base}.host.tsv"), s);
        let mut s = String::new();
        let mut g: Vec<_> = generic.into_iter().collect();
        g.sort_by(|a, b| b.1.cmp(&a.1));
        for (op, runs) in g {
            let _ = writeln!(s, "{op:#x}\t{}\t{runs}", op_name(op));
        }
        let _ = std::fs::write(format!("{base}.generic.tsv"), s);
        let mut s = String::new();
        for (p, c) in calls {
            let _ = writeln!(s, "{p}\t{c}");
        }
        let _ = std::fs::write(format!("{base}.calls.tsv"), s);
        let ext = EXT_PROF
            .with(|e| e.borrow_mut().as_mut().map(std::mem::take))
            .unwrap_or_default();
        let mut s = String::new();
        for (f, (calls, conv, call)) in &ext {
            let _ = writeln!(s, "{f}\t{calls}\t{conv}\t{call}");
        }
        let _ = std::fs::write(format!("{base}.ext.tsv"), s);
        let census = std::env::var("BVM_PROFILE_CENSUS").unwrap_or_else(|_| "Atoms".into());
        if census.split(',').any(|c| c.trim() == name) {
            let mut by: HashMap<u32, u64> = HashMap::new();
            for o in &self.world.objects {
                if matches!(o.kind, Kind::Real) && !o.deleted {
                    if let Some(t) = o.ty {
                        *by.entry(t.0).or_insert(0) += 1;
                    }
                }
            }
            let mut s = String::new();
            for (t, c) in by {
                let _ = writeln!(s, "{}\t{c}", image.text(image.types[t as usize].path));
            }
            let _ = std::fs::write(format!("{base}.objects.tsv"), s);
        }
    }
}
