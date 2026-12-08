//! The state digest (`BWORLD_STATE_DIGEST=<dir>`): the DM-reachable state of the world in a canonical order, taken at the end of
//! each system's init (the game's `System X initialized in` log line) and at fixed ticks (`BWORLD_STATE_DIGEST_TICKS=50,100`,
//! world time in deciseconds). Two runs of one image, replacements off and on, must give equal digests
//! (`runtime/tools/digest_pair.sh` compares them and names the first differing object, var and both values).
//!
//! What is in it: the image globals by name; the `world` object's variables; every live object of an image type in creation
//! order (an object is named `#n`, its creation index, so an id reused after a free names the new object), with its type, its
//! container and every stored variable by name; lists by content, followed through. What is left out: the interpreter's and
//! host's caches (field cache, `vars`/`contents` lists handed out), deleted objects, freed lists not reachable from the above.
//!
//! A digest run is deterministic: `BWORLD_STATE_DIGEST` turns on the world's deterministic clock (`world.tick_usage` 0,
//! `realtime`/`timeofday` from world time) and the runner runs a fiber until it sleeps or ends (no instruction-budget yields), so
//! a replacement that runs fewer instructions does not move a yield and change the order fibers interleave in.

use std::fmt::Write as _;

use rustydream_bvm::{ObjId, Value, Vm};

use crate::world::{Kind, World};

/// Where digests go and when they are taken.
pub struct DigestPlan {
    pub dir: std::path::PathBuf,
    /// World times (deciseconds) still to digest, ascending.
    pub ticks: Vec<f32>,
    pub taken: u32,
    /// Creation index by object id (the id's current object).
    serials: Vec<u64>,
    next: u64,
    /// Systems whose init line was written since the last digest.
    pub marks: Vec<String>,
    /// Digest numbers whose text is written to a file (`BWORLD_STATE_DIGEST_DUMP`, `all` for every one); the rest only print
    /// and index their hash (a full digest of the test world is about 900 MB).
    dump: Option<Vec<u32>>,
}

/// `world.realtime` of a digest run at world time 0 (2026-01-01 in BYOND deciseconds): the clock then follows world time.
const DIGEST_REALTIME_BASE: f64 = 8_206_272_000.0;

impl DigestPlan {
    pub fn from_env() -> Option<DigestPlan> {
        let dir = std::env::var_os("BWORLD_STATE_DIGEST")?;
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let mut ticks: Vec<f32> = std::env::var("BWORLD_STATE_DIGEST_TICKS")
            .unwrap_or_default()
            .split(',')
            .filter_map(|t| t.trim().parse().ok())
            .collect();
        ticks.sort_by(|a, b| a.total_cmp(b));
        let dump_env = std::env::var("BWORLD_STATE_DIGEST_DUMP").unwrap_or_default();
        let dump = if dump_env.trim() == "all" {
            None
        } else {
            Some(dump_env.split(',').filter_map(|t| t.trim().parse().ok()).collect())
        };
        let _ = std::fs::write(dir.join("index.txt"), "");
        eprintln!("[digest] state digests to {} (ticks {ticks:?}, text written for {dump_env:?}); deterministic clock, no budget yields", dir.display());
        Some(DigestPlan { dir, ticks, taken: 0, serials: Vec::new(), next: 0, marks: Vec::new(), dump })
    }

    pub(crate) fn note_created(&mut self, id: ObjId) {
        let i = id.0 as usize;
        if self.serials.len() <= i {
            self.serials.resize(i + 1, u64::MAX);
        }
        self.next += 1;
        self.serials[i] = self.next;
    }

    pub(crate) fn note_log(&mut self, text: &[u8]) {
        if let Some(rest) = text.strip_prefix(b"System ") {
            if let Some(at) = rest.windows(15).position(|w| w == b" initialized in") {
                self.marks.push(String::from_utf8_lossy(&rest[..at]).into_owned());
            }
        }
    }

    /// Take one digest: print its hash, append `NNN <hash> <label>` to `index.txt`, and when its number is in the dump set write
    /// the text (`NNN_<label>.txt`, one line per global, world variable and object).
    pub fn take(&mut self, vm: &Vm, world: &World, label: &str) {
        self.taken += 1;
        let text = digest_text(vm, world, &self.serials);
        let hash = rustydream_bvm::replace::fnv(text.as_bytes());
        if self.dump.as_ref().is_none_or(|d| d.contains(&self.taken)) {
            let safe: String = label.chars().take(40).map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
            let file = self.dir.join(format!("{:03}_{safe}.txt", self.taken));
            if let Err(e) = std::fs::write(&file, &text) {
                eprintln!("[digest] {}: {e}", file.display());
            }
            // The object behind each `\ref` number at this point (`NNN_refs.txt`, `<id hex> #<creation index>`): two runs may
            // give one object different slot numbers, and `digest_pair.sh` names a `[0x...]` text by the object it resolves to.
            let refs = ref_table(world, &self.serials);
            let file = self.dir.join(format!("{:03}_refs.txt", self.taken));
            if let Err(e) = std::fs::write(&file, refs) {
                eprintln!("[digest] {}: {e}", file.display());
            }
        }
        {
            use std::io::Write as _;
            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(self.dir.join("index.txt")) {
                let _ = writeln!(f, "{:03} {hash:016x} {label}", self.taken);
            }
        }
        eprintln!("[digest] {:03} {label} at t{}: {hash:016x} ({} lines, {:.1} MB)", self.taken, world.time, text.lines().count(), text.len() as f64 / 1e6);
    }
}

/// `<object id in hex> #<creation index>` for every live object: the object a `\ref` text (`[0x2000000 + id]`) names.
fn ref_table(world: &World, serials: &[u64]) -> String {
    let mut out = String::new();
    for (i, o) in world.objects.iter().enumerate() {
        if o.freed {
            continue;
        }
        if let Some(s) = serials.get(i).filter(|s| **s != u64::MAX) {
            let _ = writeln!(out, "{i:x} #{s}");
        }
    }
    out
}

/// The digest text: `G <name> = <value>`, `W <var> = <value>`, then `#n <type> in <#m|null> | var=value; ...` by creation order.
pub fn digest_text(vm: &Vm, world: &World, serials: &[u64]) -> String {
    let image = &world.image;
    // Creation index of each live object.
    let serial = |o: ObjId| -> Option<u64> {
        let rec = world.objects.get(o.0 as usize)?;
        if rec.freed {
            return None;
        }
        serials.get(o.0 as usize).copied().filter(|s| *s != u64::MAX)
    };
    let mut w = Writer { world, serial: &serial, seen: Default::default(), order: Vec::new() };
    let mut out = String::new();
    for (i, g) in image.globals.iter().enumerate() {
        let _ = write!(out, "G {} = ", String::from_utf8_lossy(image.string(g.name)));
        if let Some(v) = vm.globals.get(i) {
            w.value(v, &mut out);
        }
        out.push('\n');
    }
    let mut wv: Vec<(&[u8], &Value)> = world.world_vars.iter().map(|(k, v)| (image.string(*k), v)).collect();
    wv.sort_by(|a, b| a.0.cmp(b.0));
    for (k, v) in wv {
        let _ = write!(out, "W {} = ", String::from_utf8_lossy(k));
        w.value(v, &mut out);
        out.push('\n');
    }
    let mut live: Vec<(u64, usize)> = Vec::new();
    for (i, o) in world.objects.iter().enumerate() {
        if o.freed || o.deleted || !matches!(o.kind, Kind::Real) {
            continue;
        }
        if let Some(s) = serials.get(i).filter(|s| **s != u64::MAX) {
            live.push((*s, i));
        }
    }
    live.sort_unstable();
    for (s, i) in live {
        let o = &world.objects[i];
        let Some(ty) = o.ty else { continue };
        let info = world.types.info(ty);
        let _ = write!(out, "#{s} {} in ", String::from_utf8_lossy(image.string(image.types[ty.index()].path)));
        match o.loc.and_then(serial) {
            Some(l) => {
                let _ = write!(out, "#{l}");
            }
            None => out.push_str("null"),
        }
        if o.pos != [0; 3] {
            let _ = write!(out, " at {},{},{}", o.pos[0], o.pos[1], o.pos[2]);
        }
        out.push_str(" |");
        for slot in 0..o.slot_count() {
            let Some(&at) = info.layout.get(slot) else { continue };
            let Some((name, _)) = info.vars.get(at as usize) else { continue };
            let _ = write!(out, " {}=", String::from_utf8_lossy(image.string(*name)));
            if let Some(v) = o.slot(slot) {
                w.value(v, &mut out);
            }
            out.push(';');
        }
        let mut extra: Vec<&(rustydream_image::StrId, Value)> = o.extra.iter().collect();
        extra.sort_by(|a, b| image.string(a.0).cmp(image.string(b.0)));
        for (name, v) in extra {
            let _ = write!(out, " +{}=", String::from_utf8_lossy(image.string(*name)));
            w.value(v, &mut out);
            out.push(';');
        }
        out.push('\n');
    }
    // Every list named above, once, in the order first named (lists it holds are named in turn).
    let mut k = 0;
    while k < w.order.len() {
        let l = w.order[k];
        let _ = write!(out, "L{k} = ");
        match world.lists.get(l) {
            None => out.push_str("<freed>"),
            Some(list) => {
                out.push_str(if list.alist { "alist(" } else { "list(" });
                let items = list.items.clone();
                let assoc = list.assoc.clone();
                for (i, x) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    w.value(x, &mut out);
                    if let Some(a) = &assoc {
                        out.push('=');
                        w.value(&a[i], &mut out);
                    }
                }
                out.push(')');
            }
        }
        out.push('\n');
        k += 1;
    }
    out
}

/// Names values for the digest: objects by creation index, lists by the order they are first named (`L<k>`, listed after the
/// objects), everything else by value.
struct Writer<'a> {
    world: &'a World,
    serial: &'a dyn Fn(ObjId) -> Option<u64>,
    seen: std::collections::HashMap<u32, usize>,
    order: Vec<rustydream_bvm::ListId>,
}

impl Writer<'_> {
    fn value(&mut self, v: &Value, out: &mut String) {
        let _ = self.world;
        match v {
            Value::Null => out.push_str("null"),
            Value::Num(n) => out.push_str(&rustydream_bvm::format_number(*n)),
            Value::Str(s) => {
                out.push('"');
                for &c in s.iter() {
                    match c {
                        b'"' => out.push_str("\\\""),
                        b'\\' => out.push_str("\\\\"),
                        b'\n' => out.push_str("\\n"),
                        0x20..=0x7e => out.push(c as char),
                        _ => {
                            let _ = write!(out, "\\x{c:02x}");
                        }
                    }
                }
                out.push('"');
            }
            Value::Obj(o) => match (self.serial)(*o) {
                Some(k) => {
                    let _ = write!(out, "#{k}");
                }
                None => out.push_str("#gone"),
            },
            Value::List(l) => {
                let next = self.order.len();
                let k = *self.seen.entry(l.0).or_insert(next);
                if k == next {
                    self.order.push(*l);
                }
                let _ = write!(out, "L{k}");
            }
            Value::Type { ty, .. } => {
                let _ = write!(out, "type{}", ty.0);
            }
            Value::Prim(p) => {
                let _ = write!(out, "prim{p}");
            }
            Value::Proc(p) => {
                let _ = write!(out, "proc{}", p.0);
            }
            Value::Res(r) => {
                let _ = write!(out, "res{}", r.0);
            }
            Value::Inst(i) => {
                let _ = write!(out, "inst{i}");
            }
            Value::Hidden(h) => {
                let _ = write!(out, "hidden{h}");
            }
            Value::GlobalVars => out.push_str("globalvars"),
        }
    }
}

impl World {
    /// `world.realtime` now: the wall clock, or in a digest run a clock that follows world time.
    pub fn realtime_now(&self) -> f64 {
        if self.digest.is_some() {
            return DIGEST_REALTIME_BASE + f64::from(self.time);
        }
        crate::host::byond_realtime()
    }
}

impl crate::run::Runner {
    /// A digest after a slice in which systems wrote their init line.
    pub(crate) fn take_digests(&mut self) {
        let Some(mut plan) = self.world.digest.take() else { return };
        // Systems that finished in the same slice share one state: one digest, labelled with all of them.
        let marks = std::mem::take(&mut plan.marks);
        if !marks.is_empty() {
            plan.take(&self.vm, &self.world, &format!("init {}", marks.join(", ")));
        }
        self.world.digest = Some(plan);
    }

    /// The clock is about to move to `t`: a digest for each listed tick it passes.
    pub(crate) fn take_tick_digests(&mut self, t: f32) {
        let Some(mut plan) = self.world.digest.take() else { return };
        while plan.ticks.first().is_some_and(|k| *k < t) {
            let k = plan.ticks.remove(0);
            plan.take(&self.vm, &self.world, &format!("tick {k}"));
        }
        self.world.digest = Some(plan);
    }
}
