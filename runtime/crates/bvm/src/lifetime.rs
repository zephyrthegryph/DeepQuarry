//! Object and list lifetime (runtime_speed_3, part 1): reference counts of stored places, the reclaim step that destroys what
//! nothing holds, `del`, and `refcount()`.
//!
//! The rules come from DreamDaemon 516.1687 (host corpus `host_lifetime.dm`):
//! - An object or list is destroyed at once when the last reference goes: a local overwritten or going out of scope at proc
//!   return, a list item removed, a holder destroyed (what it held goes next, last held first). `Del()` runs first.
//! - References are vars, list items and associated values, globals, a proc's locals, arguments, `src`, `usr` and `.`, the
//!   interpreter's registers (the field cache, the key register, the last value), a `for` loop's copy of its list, a sleeping
//!   proc's whole state, `tag` (the tag registry), an atom's container (the map), a `vars` list (it holds its object).
//! - `Del()` reaching the built-in `..()` deletes the object: every reference reads null from then on and the procs running on
//!   it stop. A `Del()` that does not call `..()` leaves it alive (a later drop runs `Del()` again). A destroyed object's id is
//!   given to the next object made.
//! - Cycles are not collected.
//!
//! Counting: a place that stores a value counts it ([`crate::list::Counts`]); the running fiber's value stack and registers are
//! not counted (they change every instruction) and are searched instead before anything is freed, and a fiber that stops
//! running counts them while it waits ([`Vm::park`]).

use crate::host::Host;
use crate::ids::{ListId, ObjId};
use crate::value::Value;
use crate::vm::{Fiber, Frame, IterState, RetMode, Vm};

/// What the reclaim step did, for the profile and the boot report.
#[derive(Clone, Debug, Default)]
pub struct LifetimeStats {
    pub objects_freed: u64,
    pub lists_freed: u64,
    /// `Del()` procs run because an object's count reached zero.
    pub gc_dels: u64,
    /// Objects a zero-count `Del()` kept alive by storing them (it did not call `..()`).
    pub resurrected: u64,
    /// Objects `del` deleted (each a tombstone until nothing holds it).
    pub deleted: u64,
    /// Candidates kept because a temporary (the running fiber's stack or a register) still held them.
    pub kept_by_temporaries: u64,
    pub reclaims: u64,
}

impl Vm {
    /// `*slot = v` for a counted place: `v` is counted, the old value released. Numbers and text skip the counts.
    #[inline(always)]
    pub(crate) fn store_counted<H: Host>(host: &mut H, slot: &mut Value, v: Value) {
        if matches!(v, Value::Obj(_) | Value::List(_)) || matches!(slot, Value::Obj(_) | Value::List(_)) {
            let rc = &mut host.lists().rc;
            rc.inc(&v);
            let old = std::mem::replace(slot, v);
            rc.dec(&old);
        } else {
            *slot = v;
        }
    }

    /// `local = v` / `arg = v` (`arg` picks the slot vector): a counted store that also ends what the statement before left in
    /// the expression registers. When the value the variable let go is the one `cache` or `cache_key` still names (the register
    /// was loaded from this variable: `a.other = x; a = null`), the register lets go too, so the value goes when its last real
    /// reference goes, as on DreamDaemon (the `lt_chain` and `lt_gc_pattern` goldens).
    #[inline(always)]
    pub(crate) fn store_var<H: Host>(&mut self, host: &mut H, f: &mut Frame, depth: usize, arg: bool, i: usize, v: Value) {
        let slot = if arg { &mut f.args[i] } else { &mut f.locals[i] };
        if !(matches!(v, Value::Obj(_) | Value::List(_)) || matches!(slot, Value::Obj(_) | Value::List(_))) {
            *slot = v;
            return;
        }
        let rc = &mut host.lists().rc;
        rc.inc(&v);
        let old = std::mem::replace(slot, v);
        if f.cache_saved.is_empty() && f.key_saved.is_empty() {
            for r in [&mut f.cache, &mut f.cache_key] {
                let same = match (&*r, &old) {
                    (Value::Obj(a), Value::Obj(b)) => a == b,
                    (Value::List(a), Value::List(b)) => a == b,
                    _ => false,
                };
                if same {
                    *r = Value::Null;
                }
            }
        }
        rc.dec(&old);
        // A store ends a statement: what the last reclaim kept for this frame's temporaries is looked at again, and what was made
        // since is due (a build without statement markers has no `DbgLine` to say so).
        self.fresh_due = true;
        if depth <= self.kept_depth {
            self.rc_kept = 0;
        }
    }

    /// A loop's snapshot holds its items (and the list a key/value loop reads).
    pub(crate) fn count_iter<H: Host>(host: &mut H, it: &IterState) {
        let rc = &mut host.lists().rc;
        for v in &it.items {
            rc.inc(v);
        }
        if let Some(l) = it.pairs {
            rc.inc_list(l);
        }
    }

    pub(crate) fn drop_iter<H: Host>(host: &mut H, it: Option<IterState>) {
        if let Some(it) = it {
            let rc = &mut host.lists().rc;
            for v in &it.items {
                rc.dec(v);
            }
            if let Some(l) = it.pairs {
                rc.dec_list(l);
            }
        }
    }

    /// The places of a frame leaving the fiber stop holding their values: locals, arguments, `src`, `usr`, `.`, the `args`
    /// list and the loops' snapshots.
    pub(crate) fn release_frame_places<H: Host>(host: &mut H, f: &mut Frame) {
        let rc = &mut host.lists().rc;
        for v in f.locals.iter().chain(f.args.iter()) {
            rc.dec(v);
        }
        rc.dec(&f.src);
        rc.dec(&f.usr);
        rc.dec(&f.dot);
        if let Some(l) = f.args_list.take() {
            rc.dec_list(l);
        }
        let it = f.iter.take();
        let saved = std::mem::take(&mut f.iter_saved);
        Self::drop_iter(host, it);
        for it in saved {
            Self::drop_iter(host, it);
        }
    }

    /// Every frame of `fib` ends (a fatal error or an abort with no caller).
    pub(crate) fn release_all_frames<H: Host>(host: &mut H, fib: &mut Fiber) {
        if fib.parked {
            Self::unpark(host, fib);
        }
        while let Some(mut f) = fib.frames.pop() {
            Self::release_frame_places(host, &mut f);
        }
        fib.stack.clear();
    }

    /// A copy of a frame (spawn) holds what the frame holds.
    pub(crate) fn retain_frame<H: Host>(host: &mut H, f: &Frame) {
        let rc = &mut host.lists().rc;
        for v in f.locals.iter().chain(f.args.iter()) {
            rc.inc(v);
        }
        rc.inc(&f.src);
        rc.inc(&f.usr);
        rc.inc(&f.dot);
        if let Some(l) = f.args_list {
            rc.inc_list(l);
        }
        if let Some(it) = &f.iter {
            Self::count_iter(host, it);
        }
        for it in f.iter_saved.iter().flatten() {
            Self::count_iter(host, it);
        }
    }

    /// Calls `f` with every temporary of a fiber: the value stack and each frame's registers (and, unless `refcount` asks,
    /// the value a frame gives its caller when it returns, which DreamDaemon keeps on its stack and does not report).
    fn each_temporary(fib: &Fiber, refcount: bool, mut f: impl FnMut(&Value)) {
        for v in &fib.stack {
            f(v);
        }
        for fr in &fib.frames {
            f(&fr.cache);
            f(&fr.cache_key);
            f(&fr.eval);
            for v in fr.cache_saved.iter().chain(fr.key_saved.iter()) {
                f(v);
            }
            if let (RetMode::PushValue(v), false) = (&fr.mode, refcount) {
                f(v);
            }
        }
    }

    /// A statement begins (`DbgLine`): what the reclaim step kept because a temporary held it (a value on the stack, a register)
    /// is looked at again, the statement that used it being over (`new /x` as a statement, a call's discarded return value).
    /// The registers themselves stay: the compiler reuses `cache` across statements (`src.a = 1` then `field(b)` on the next line).
    #[inline]
    pub(crate) fn statement_boundary(&mut self, fib: &mut Fiber) {
        self.retry_kept(fib);
    }

    /// Look again at what the last reclaim kept for a temporary, unless every such temporary sits in a frame below the running
    /// one (`kept_depth`): a value an outer frame's stack holds across a call (`merge(sort(a), sort(b))`) cannot go before that
    /// frame runs again, so the calls in between do not rescan for it.
    #[inline(always)]
    pub(crate) fn retry_kept(&mut self, fib: &Fiber) {
        self.fresh_due = true;
        if fib.frames.len() <= self.kept_depth {
            self.rc_kept = 0;
        }
    }

    /// A fiber stops running (it sleeps, yields or waits to start): its temporaries become counted places while it waits.
    pub(crate) fn park<H: Host>(host: &mut H, fib: &mut Fiber) {
        if fib.parked {
            return;
        }
        let rc = &mut host.lists().rc;
        Self::each_temporary(fib, false, |v| rc.inc(v));
        fib.parked = true;
    }

    /// A parked fiber runs again: its temporaries stop being counted (the reclaim step searches them while it runs).
    pub(crate) fn unpark<H: Host>(host: &mut H, fib: &mut Fiber) {
        if !fib.parked {
            return;
        }
        let rc = &mut host.lists().rc;
        Self::each_temporary(fib, false, |v| rc.dec(v));
        fib.parked = false;
    }

    /// The innermost frame (index into `fib.frames`) whose temporaries hold `v`: its part of the value stack, its registers, the
    /// value it gives back on return. Searched from the top of the stack down, so a value just made (on top) is found at once.
    fn temporary_depth(fib: &Fiber, v: &Value) -> Option<usize> {
        let same = |t: &Value| match (t, v) {
            (Value::Obj(a), Value::Obj(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            _ => false,
        };
        let mut end = fib.stack.len();
        for (k, fr) in fib.frames.iter().enumerate().rev() {
            let base = fr.base.min(end);
            if fib.stack[base..end].iter().rev().any(same) {
                return Some(k);
            }
            if same(&fr.cache)
                || same(&fr.cache_key)
                || same(&fr.eval)
                || fr.cache_saved.iter().chain(fr.key_saved.iter()).any(same)
                || matches!(&fr.mode, RetMode::PushValue(r) if same(r))
            {
                return Some(k);
            }
            end = base;
        }
        fib.stack[..end].iter().any(same).then_some(0)
    }

    /// Where a temporary of `fib` holds `v` (`BVM_RC_KEEP_TRACE`): the stack slot or the frame register, for the trace of what
    /// the reclaim step kept.
    fn temporary_holder(&self, fib: &Fiber, v: &Value) -> String {
        let same = |t: &Value| match (t, v) {
            (Value::Obj(a), Value::Obj(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            _ => false,
        };
        let mut at = Vec::new();
        for (i, t) in fib.stack.iter().enumerate() {
            if same(t) {
                // The frame whose part of the stack holds it.
                let owner = fib.frames.iter().enumerate().rev().find(|(_, f)| f.base <= i);
                let who = owner.map_or(String::from("-"), |(d, f)| format!("{}#{d} pc {}", self.proc_label(f.proc), f.pc));
                at.push(format!("stack[{i}/{}] of {who}", fib.stack.len()));
            }
        }
        for (d, fr) in fib.frames.iter().enumerate() {
            let p = self.proc_label(fr.proc);
            for (name, r) in [("cache", &fr.cache), ("cache_key", &fr.cache_key), ("eval", &fr.eval)] {
                if same(r) {
                    at.push(format!("{p}#{d}.{name} pc {}", fr.pc));
                }
            }
            if fr.cache_saved.iter().chain(fr.key_saved.iter()).any(same) {
                at.push(format!("{p}#{d}.saved"));
            }
            if let RetMode::PushValue(r) = &fr.mode {
                if same(r) {
                    at.push(format!("{p}#{d}.return"));
                }
            }
        }
        at.join(", ")
    }

    /// Whether the reclaim step has work: something reached zero since the last one kept what it kept.
    #[inline(always)]
    pub(crate) fn reclaim_due<H: Host>(&self, host: &mut H) -> bool {
        self.nest == 0 && {
            let rc = &host.lists().rc;
            rc.zero.len() > self.rc_kept || (self.fresh_due && !rc.fresh.is_empty())
        }
    }

    /// Destroy what nothing holds: every object and list whose count is zero and that no temporary of the running fiber holds.
    /// An object's `Del()` runs first (DreamDaemon calls it when an object is collected); what a freed holder held is released
    /// and taken in the same pass, last held first. Runs only at an instruction boundary of the outermost interpreter loop
    /// (`nest == 0`): a host built-in that called into DM may hold popped values no stack shows.
    pub(crate) fn reclaim<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) {
        self.fresh_due = false;
        if self.nest != 0 || !host.collects() {
            self.rc_kept = host.lists().rc.zero.len();
            return;
        }
        {
            let rc = &mut host.lists().rc;
            rc.zero.append(&mut rc.fresh);
        }
        self.lifetime.reclaims += 1;
        self.kept_depth = usize::MAX;
        // Read once: reclaim runs after most stores, and an environment read takes a process-wide lock.
        static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let trace = *TRACE.get_or_init(|| std::env::var_os("BVM_RC_KEEP_TRACE").is_some());
        if trace {
            eprintln!("[rc-reclaim] {:?} at {}", host.lists().rc.zero, fib.frames.last().map(|f| format!("{} pc {}", self.proc_label(f.proc), f.pc)).unwrap_or_default());
        }
        let mut keep: Vec<Value> = Vec::new();
        while let Some(v) = host.lists().rc.zero.pop() {
            match v {
                Value::Obj(o) => {
                    if host.lists().rc.obj_refs(o) > 0 || host.is_free(o) {
                        continue;
                    }
                    if let Some(depth) = Self::temporary_depth(fib, &v) {
                        if trace {
                            eprintln!("[rc-keep] {v:?} kept: {}", self.temporary_holder(fib, &v));
                        }
                        self.kept_depth = self.kept_depth.min(depth + 1);
                        if !keep.iter().any(|k| matches!(k, Value::Obj(x) if *x == o)) {
                            self.lifetime.kept_by_temporaries += 1;
                            keep.push(v);
                        }
                        continue;
                    }
                    self.collect_object(host, o);
                }
                Value::List(l) => {
                    if host.lists().rc.list_refs(l) > 0 {
                        continue;
                    }
                    if !host.lists().exists(l) {
                        host.lists().release_id(l);
                        continue;
                    }
                    if let Some(depth) = Self::temporary_depth(fib, &v) {
                        if trace {
                            eprintln!("[rc-keep] {v:?} kept: {}", self.temporary_holder(fib, &v));
                        }
                        self.kept_depth = self.kept_depth.min(depth + 1);
                        if !keep.iter().any(|k| matches!(k, Value::List(x) if *x == l)) {
                            self.lifetime.kept_by_temporaries += 1;
                            keep.push(v);
                        }
                        continue;
                    }
                    self.free_list(host, l);
                }
                _ => {}
            }
        }
        let rc = &mut host.lists().rc;
        rc.zero.extend(keep);
        self.rc_kept = rc.zero.len();
    }

    /// An object nothing holds: its `Del()` (when its type has one), then free it unless `Del()` stored it somewhere.
    fn collect_object<H: Host>(&mut self, host: &mut H, o: ObjId) {
        if host.is_deleted(o) {
            // A tombstone `del` left: the last stale reference went.
            host.free_object(o);
            self.lifetime.objects_freed += 1;
            return;
        }
        if !host.collectable(o) {
            return;
        }
        if let Some(p) = self.del_proc(host, o) {
            self.lifetime.gc_dels += 1;
            self.drop_regex(host, o);
            // `Del()` runs as a nested call: its frame holds `src`, so the count is back to zero after it unless it kept the object.
            let r = self.call_sync(host, p, Value::Obj(o), Vec::new());
            if let Err(e) = r {
                host.report_error(&e.message);
            }
            if host.lists().rc.obj_refs(o) > 0 {
                if !host.is_deleted(o) {
                    self.lifetime.resurrected += 1;
                }
                // Deleted by its `..()` but still named somewhere: a tombstone until those let go.
                return;
            }
        }
        self.drop_regex(host, o);
        if let Some(l) = self.vars_lists.get(&o).copied() {
            if host.lists().get(l).is_none_or(|x| x.vars_of != Some(o)) {
                self.vars_lists.remove(&o);
            }
        }
        host.free_object(o);
        self.lifetime.objects_freed += 1;
    }

    /// Free a list nothing holds: what it held is released; a `vars` list lets go of its object.
    fn free_list<H: Host>(&mut self, host: &mut H, l: ListId) {
        let vars_of = host.lists().get(l).and_then(|x| x.vars_of);
        host.list_freed(l);
        host.lists().free(l);
        self.lifetime.lists_freed += 1;
        if let Some(o) = vars_of {
            if self.vars_lists.get(&o) == Some(&l) {
                self.vars_lists.remove(&o);
            }
        }
    }

    /// The `Del` proc of an object's type, if the program defines one.
    pub(crate) fn del_proc<H: Host>(&mut self, host: &mut H, o: ObjId) -> Option<rustydream_image::ProcId> {
        let ty = host.type_of(o)?;
        let i = ty.index();
        if self.del_procs.len() <= i {
            self.del_procs.resize(i + 1, None);
        }
        if let Some(p) = self.del_procs[i] {
            return p;
        }
        let p = self.find_str(b"Del").and_then(|sid| self.find_proc(ty, sid));
        self.del_procs[i] = Some(p);
        p
    }

    /// `del x` of an object: its `Del()` when the type has one (whose `..()` deletes it), else the built-in deletion.
    pub(crate) fn del_object<H: Host>(&mut self, host: &mut H, o: ObjId) -> Result<(), String> {
        if host.is_deleted(o) {
            return Ok(());
        }
        match self.del_proc(host, o) {
            Some(p) => {
                self.call_sync(host, p, Value::Obj(o), Vec::new()).map_err(|e| e.message)?;
            }
            None => self.builtin_delete(host, o)?,
        }
        Ok(())
    }

    /// The built-in `/datum/Del`: the object is deleted (every reference reads null; procs running on it stop).
    pub(crate) fn builtin_delete<H: Host>(&mut self, host: &mut H, o: ObjId) -> Result<(), String> {
        if host.is_deleted(o) {
            return Ok(());
        }
        self.drop_regex(host, o);
        host.delete_object(o)?;
        if host.is_deleted(o) {
            self.lifetime.deleted += 1;
            if host.lists().rc.obj_refs(o) == 0 && host.collects() {
                // Nothing names it: the reclaim step frees the tombstone at the next boundary.
                host.lists().rc.zero.push(Value::Obj(o));
            }
        }
        Ok(())
    }

    /// `refcount(x)`: the counted places that hold `x` plus the running fiber's temporaries (its stack and registers; the
    /// argument itself was popped). A `vars` list is also held by its object's cache of it (DreamDaemon: host corpus
    /// `lt_refcount_places`, "vars list 2").
    pub(crate) fn refcount_of<H: Host>(&mut self, host: &mut H, fib: &Fiber, target: &Value) -> usize {
        let mut n = match target {
            Value::Obj(o) => host.lists().rc.obj_refs(*o) as usize,
            Value::List(l) => {
                let base = host.lists().rc.list_refs(*l) as usize;
                base + usize::from(host.lists().get(*l).is_some_and(|x| x.vars_of.is_some()))
            }
            _ => return 0,
        };
        if !fib.parked {
            Self::each_temporary(fib, true, |t| {
                let same = match (t, target) {
                    (Value::Obj(a), Value::Obj(b)) => a == b,
                    (Value::List(a), Value::List(b)) => a == b,
                    _ => false,
                };
                if same {
                    n += 1;
                }
            });
        }
        n
    }
}
