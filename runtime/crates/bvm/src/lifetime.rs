//! Object and list lifetime (runtime_speed_3 part 1, deferred in runtime_speed_4 step 1): reference counts of heap places, the
//! zero table and the reclaim pass that destroys what nothing holds, `del`, and `refcount()`.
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
//! Deferred counting (runtime_speed_4 step 1). Only heap places count: object var slots, list items and associated values,
//! globals, the host's holders, a loop's snapshot, and the frames and stack of a fiber that is not running ([`Vm::park`]). The
//! running fiber's frames are not counted: locals, arguments, `src`, `usr`, `.`, its `args` list, the value stack and the
//! registers change on nearly every instruction and almost every such store is undone a moment later.
//! - The zero table ([`crate::list::Counts::zero`]): an object or list whose heap count reaches zero, or that was just made, goes
//!   there instead of being freed; so does a value a local, argument or frame place lets go of while its heap count is zero.
//! - The reclaim pass ([`Vm::reclaim`]) scans the running fiber's frames and stack once, marks what they hold ([`Mark`]), and
//!   frees every table entry still at zero and unmarked; marked entries stay in the table for a later pass.
//! - Reclaim points: the instruction after a local lets go of an uncounted value, a statement boundary or a discarded value
//!   when the table has new entries, a return, before the fiber sleeps or stops, and before `refcount()`, `locate()` and a
//!   tag lookup (where a program can see whether something is gone). DreamDaemon frees at once; these points keep the
//!   difference out of sight: `Del()` runs before the next statement.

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
    /// Candidates kept because the running fiber (a frame place, its stack or a register) still held them.
    pub kept_by_temporaries: u64,
    /// Reclaim rounds that had a zero-count candidate (each scanned the running fiber from the top down).
    pub reclaims: u64,
    /// Scans that stopped above the bottom frame because every candidate left was made after the frames under were frozen.
    pub scan_stops: u64,
    /// Reclaim passes that found every candidate counted again (no scan).
    pub reclaims_cheap: u64,
    /// Values looked at by the scans (frame places, stack slots, registers).
    pub scanned: u64,
    /// Made values a local or argument took straight from the zero table (no pass needed to find them).
    pub kept_on_store: u64,
}

/// What reclaim passes know of an object or list ([`Vm::rc_marks_obj`]): whether the last pass that looked at it found the running
/// fiber holding it, where, and whether it is on the kept list now.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Mark {
    /// The pass ([`Vm::rc_epoch`]) that last made it a candidate.
    pub epoch: u32,
    /// The frame (index + 1) the scan found holding it (the innermost holder: the scan goes down from the running frame).
    pub hold: u32,
    /// [`MARK_CANDIDATE`] until the scan finds it, then [`MARK_FOUND`].
    pub state: u8,
    /// A named place (a local, argument, `src`, `usr`, `.`, `args`) of the `hold` frame holds it, not only its stack or registers.
    pub named: bool,
    /// Kept with this `hold`: the frame still holds it unless it ran again since (then the next pass looks again).
    pub live: bool,
    /// On the kept list ([`Vm::rc_kept_list`]), once.
    pub listed: bool,
}

pub(crate) const MARK_CANDIDATE: u8 = 1;
pub(crate) const MARK_FOUND: u8 = 2;

#[inline(always)]
fn heap_kind(v: &Value) -> bool {
    matches!(v, Value::Obj(_) | Value::List(_))
}

/// The same object or list (other values: false).
#[inline(always)]
fn same_ref(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Obj(x), Value::Obj(y)) => x == y,
        (Value::List(x), Value::List(y)) => x == y,
        _ => false,
    }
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

    /// A place of frame index `frame` of the running fiber let go of `old` (not counted). An object or list whose heap count is
    /// zero is always in the zero table or the kept list (made with none, put there when the count reached zero, or kept by a
    /// pass), so letting go only makes a pass due at the next instruction (DreamDaemon frees at once). Not when the last pass
    /// kept `old` for a frame under `frame`: that frame is frozen until `frame` returns, so it still holds it.
    #[inline(always)]
    pub(crate) fn let_go<H: Host>(&mut self, host: &mut H, old: &Value, frame: usize) {
        let rc = &mut host.lists().rc;
        let (zero, m) = match old {
            Value::Obj(o) => (rc.obj_refs(*o) == 0, self.rc_marks_obj.get_mut(o.0 as usize)),
            Value::List(l) => (rc.list_refs(*l) == 0, self.rc_marks_list.get_mut(l.0 as usize)),
            _ => return,
        };
        if let Some(m) = m {
            if m.live && self.nest == 0 && (m.hold as usize) <= frame {
                return;
            }
            // A kept entry a named place of the running frame held: the next pass looks at it again (one the running frame's
            // named places still hold is not, [`Vm::reclaim`]). Counted or not: a counted one leaves the kept list there.
            m.live = false;
        }
        if !zero || !rc.collecting {
            return;
        }
        rc.due = true;
    }

    /// The running frame's Cache register = `v` (a field access, a method call's receiver): the receiver it held may have been
    /// the last reference (`f(new /x).y`: DreamDaemon keeps the value in the register until the next one replaces it).
    #[inline(always)]
    pub(crate) fn set_cache<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, v: Value) {
        let frame = fib.frames.len().saturating_sub(1);
        let f = Vm::frame(fib);
        // The common case: the register already names this value (`src.a`, `src.b`): nothing let go.
        if same_ref(&f.cache, &v) {
            return;
        }
        let old = std::mem::replace(&mut f.cache, v);
        if heap_kind(&old) {
            self.let_go(host, &old, frame);
        }
    }

    /// The running frame's key register = `v`.
    #[inline(always)]
    pub(crate) fn set_cache_key<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, v: Value) {
        let frame = fib.frames.len().saturating_sub(1);
        let old = std::mem::replace(&mut Vm::frame(fib).cache_key, v);
        if heap_kind(&old) {
            self.let_go(host, &old, frame);
        }
    }

    /// `local = v` / `arg = v` (`arg` picks the slot vector) of the running fiber: not counted. The value the variable let go
    /// may have been the last reference ([`Vm::let_go`]). When it is the one `cache` or `cache_key` still names (the
    /// register was loaded from this variable: `a.other = x; a = null`), the register lets go too, so the value goes when its
    /// last real reference goes, as on DreamDaemon (the `lt_chain` and `lt_gc_pattern` goldens).
    #[inline(always)]
    /// The variable is grown into the frame if the frame has fewer.
    pub(crate) fn store_var<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, arg: bool, i: usize, v: Value) {
        let depth = fib.frames.len();
        if arg {
            fib.arg_grown(i);
        } else {
            fib.local_grown(i);
        }
        let (f, locals, args) = fib.top_parts();
        infer_note!(host, if arg { crate::infercheck::Place::Arg(f.proc, i as u32) } else { crate::infercheck::Place::Local(f.proc, i as u32) }, &v);
        let slot = if arg { &mut args[i] } else { &mut locals[i] };
        let old = std::mem::replace(slot, v);
        if same_ref(&old, slot) {
            // `L += x` stores the list it read back: nothing changes hands.
            return;
        }
        if heap_kind(slot) && self.nest == 0 {
            self.stored_in_frame(host, slot, depth);
        }
        if !heap_kind(&old) {
            return;
        }
        if f.saved().0.is_empty() && f.saved().1.is_empty() {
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
        // `depth` is the frame count: frames under the running one are named 1..depth - 1 (index + 1).
        self.let_go(host, &old, depth.saturating_sub(1));
    }

    /// A local or argument of frame `depth - 1` (the running one) now holds `v`. The common case `var/x = new /y` (or `list()`):
    /// the value made last, still uncounted, goes straight from the zero table to the kept list, held by that frame's named
    /// place, so the next statement needs no pass to find it there.
    #[inline]
    fn stored_in_frame<H: Host>(&mut self, host: &mut H, v: &Value, depth: usize) {
        let rc = &mut host.lists().rc;
        // Only the value made last (still the table's last entry) and not stored on the heap meanwhile.
        if !rc.zero.last().is_some_and(|z| same_ref(z, v)) {
            return;
        }
        let zero = match v {
            Value::Obj(o) => rc.obj_refs(*o) == 0,
            Value::List(l) => rc.list_refs(*l) == 0,
            _ => false,
        };
        if !zero {
            return;
        }
        let m = match v {
            Value::Obj(o) => {
                let i = o.0 as usize;
                if i >= self.rc_marks_obj.len() {
                    self.rc_marks_obj.resize(i + 1, Mark::default());
                }
                &mut self.rc_marks_obj[i]
            }
            Value::List(l) => {
                let i = l.0 as usize;
                if i >= self.rc_marks_list.len() {
                    self.rc_marks_list.resize(i + 1, Mark::default());
                }
                &mut self.rc_marks_list[i]
            }
            _ => return,
        };
        rc.zero.pop();
        *m = Mark { epoch: 0, hold: depth as u32, state: MARK_FOUND, named: true, live: true, listed: m.listed };
        self.lifetime.kept_on_store += 1;
        if !m.listed {
            m.listed = true;
            self.rc_kept_list.push(v.clone());
        }
    }

    /// `.`, `src` or `usr` of the running frame = `v`: not counted; the old value may have been the last reference.
    #[inline(always)]
    pub(crate) fn store_frame_place<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, which: FramePlace, v: Value) {
        let depth = fib.frames.len();
        if matches!(which, FramePlace::Dot) {
            let _p = Vm::frame(fib).proc;
            infer_note!(host, crate::infercheck::Place::Dot(_p), &v);
        }
        let f = Vm::frame(fib);
        let slot = match which {
            FramePlace::Dot => &mut f.dot,
            FramePlace::Src => &mut f.src,
            FramePlace::Usr => &mut f.usr,
        };
        let old = std::mem::replace(slot, v);
        self.let_go(host, &old, depth.saturating_sub(1));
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

    /// A frame of the running fiber ends: its loops' snapshots (counted) let go, and what its places held (not counted) may have
    /// been the last reference to something ([`Vm::let_go`]; `top` is the frame's index). `slots` is the fiber's slot region,
    /// which still holds the frame's locals and arguments (the caller truncates it after).
    pub(crate) fn release_frame_places<H: Host>(&mut self, host: &mut H, f: &mut Frame, slots: &[Value], top: usize) {
        // The places keep their values (a trace prints `src` after this; the slots go when the region is truncated).
        let s = f.slots as usize;
        for v in &slots[s..s + f.nlocals as usize + f.nargs as usize] {
            self.let_go(host, v, top);
        }
        for v in [&f.src, &f.usr, &f.dot] {
            self.let_go(host, v, top);
        }
        // Its registers (temporaries of this frame) go too.
        for v in [&f.cache, &f.cache_key, &f.eval] {
            self.let_go(host, v, top);
        }
        if let Some(c) = f.cold.as_mut() {
            if let Some(l) = c.args_list.take() {
                self.let_go(host, &Value::List(l), top);
            }
            let it = c.iter.take();
            let saved = std::mem::take(&mut c.iter_saved);
            Self::drop_iter(host, it);
            for it in saved {
                Self::drop_iter(host, it);
            }
        }
    }

    /// Every frame of `fib` ends (a fatal error or an abort with no caller).
    pub(crate) fn release_all_frames<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) {
        if fib.parked {
            Self::unpark(host, fib);
        }
        while let Some(mut f) = fib.frames.pop() {
            let top = fib.frames.len();
            self.release_frame_places(host, &mut f, &fib.slots, top);
            fib.slots.truncate(f.slots as usize);
        }
        let stack = std::mem::take(&mut fib.stack);
        for v in stack {
            self.let_go(host, &v, 0);
        }
    }

    /// Calls `f` with every value of a fiber's frames that the heap counts do not include while it runs: each frame's named
    /// places (locals, arguments, `src`, `usr`, `.`, its `args` list), its part of the value stack and its registers (and, unless
    /// `refcount` asks, the value a frame gives its caller when it returns, which DreamDaemon keeps on its stack and does not
    /// report). `f` gets the value, the frame index and whether the place is named.
    #[inline]
    fn each_frame_value(fib: &Fiber, refcount: bool, mut f: impl FnMut(&Value, usize, bool)) {
        let mut end = fib.stack.len();
        for (k, fr) in fib.frames.iter().enumerate().rev() {
            let base = fr.base.min(end);
            for v in &fib.stack[base..end] {
                f(v, k, false);
            }
            end = base;
            for v in fib.locals_of(k).iter().chain(fib.args_of(k).iter()).chain([&fr.src, &fr.usr, &fr.dot]) {
                f(v, k, true);
            }
            if let Some(l) = fr.args_list() {
                f(&Value::List(l), k, true);
            }
            let (cs, ks) = fr.saved();
            for v in [&fr.cache, &fr.cache_key, &fr.eval].into_iter().chain(cs.iter()).chain(ks.iter()) {
                f(v, k, false);
            }
            if let (RetMode::PushValue(v), false) = (&fr.mode, refcount) {
                f(v, k, false);
            }
        }
        for v in &fib.stack[..end] {
            f(v, 0, false);
        }
    }

    /// A statement begins (`DbgLine`): a pass is due when the zero table has entries (made values, heap counts that reached zero),
    /// or when this frame (or one under it) may have let go of a stack value or register the last pass kept something for
    /// (`kept_depth`). The registers themselves stay: the compiler reuses `cache` across statements (`src.a = 1` then
    /// `field(b)` on the next line).
    #[inline(always)]
    pub(crate) fn statement_boundary<H: Host>(&mut self, host: &mut H, fib: &Fiber) {
        let rc = &mut host.lists().rc;
        if !rc.zero.is_empty() || fib.frames.len() <= self.kept_depth {
            rc.due = true;
        }
    }

    /// A fiber stops running (it sleeps, yields or waits to start): its frames and stack become counted places while it waits.
    pub(crate) fn park<H: Host>(host: &mut H, fib: &mut Fiber) {
        if fib.parked {
            return;
        }
        let rc = &mut host.lists().rc;
        Self::each_frame_value(fib, false, |v, _, _| rc.inc(v));
        fib.parked = true;
    }

    /// A parked fiber runs again: its frames stop being counted (the reclaim pass scans them while it runs). What reaches zero
    /// goes in the zero table.
    pub(crate) fn unpark<H: Host>(host: &mut H, fib: &mut Fiber) {
        if !fib.parked {
            return;
        }
        let rc = &mut host.lists().rc;
        Self::each_frame_value(fib, false, |v, _, _| rc.dec(v));
        fib.parked = false;
    }

    /// Where the running fiber holds `v` (`BVM_RC_KEEP_TRACE`): the stack slot, the frame place or register, for the trace of
    /// what the reclaim pass kept.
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
            for (name, r) in [("cache", &fr.cache), ("cache_key", &fr.cache_key), ("eval", &fr.eval), ("src", &fr.src), ("usr", &fr.usr), ("dot", &fr.dot)] {
                if same(r) {
                    at.push(format!("{p}#{d}.{name} pc {}", fr.pc));
                }
            }
            for (i, l) in fib.locals_of(d).iter().enumerate() {
                if same(l) {
                    at.push(format!("{p}#{d}.local{i} pc {}", fr.pc));
                }
            }
            for (i, a) in fib.args_of(d).iter().enumerate() {
                if same(a) {
                    at.push(format!("{p}#{d}.arg{i} pc {}", fr.pc));
                }
            }
            if fr.args_list().is_some_and(|l| same(&Value::List(l))) {
                at.push(format!("{p}#{d}.args"));
            }
            if fr.saved().0.iter().chain(fr.saved().1.iter()).any(same) {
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

    /// A reclaim pass's candidates: give each a fresh mark of this pass (state candidate); a value listed twice goes once.
    fn mark_candidate(&mut self, v: &Value, e: u32) -> bool {
        let m = match v {
            Value::Obj(o) => {
                let i = o.0 as usize;
                if i >= self.rc_marks_obj.len() {
                    self.rc_marks_obj.resize(i + 1, Mark::default());
                }
                &mut self.rc_marks_obj[i]
            }
            Value::List(l) => {
                let i = l.0 as usize;
                if i >= self.rc_marks_list.len() {
                    self.rc_marks_list.resize(i + 1, Mark::default());
                }
                &mut self.rc_marks_list[i]
            }
            _ => return false,
        };
        if m.epoch == e {
            return false;
        }
        *m = Mark { epoch: e, hold: 0, state: MARK_CANDIDATE, named: false, live: false, listed: m.listed };
        true
    }

    /// The scan of a reclaim pass, from the running frame down: each candidate (marked by [`Vm::mark_candidate`]) a frame holds is
    /// marked found there (its index + 1 in `hold`, whether a named place holds it). Stops when every candidate is found, or when
    /// every candidate still unfound was made at or after the push of the frame above the next one down (that frame and all under
    /// it were frozen before it existed). Returns how many were found. `extra`: values the caller holds outside the fiber.
    fn scan_fiber(&mut self, host: &mut impl Host, fib: &Fiber, cands: &[Value], extra: &[Value], e: u32) -> usize {
        let mut unfound = cands.len();
        let mut scanned = 0u64;
        let mo = &mut self.rc_marks_obj;
        let mut ml = &mut self.rc_marks_list;
        let mut mo = mo;
        macro_rules! put {
            ($v:expr, $k:expr, $named:expr) => {{
                scanned += 1;
                let m = match $v {
                    Value::Obj(o) => mo.get_mut(o.0 as usize),
                    Value::List(l) => ml.get_mut(l.0 as usize),
                    _ => None,
                };
                if let Some(m) = m {
                    if m.epoch == e {
                        if m.state == MARK_CANDIDATE {
                            m.state = MARK_FOUND;
                            m.hold = $k as u32 + 1;
                            m.named = $named;
                            unfound -= 1;
                        } else if $named && m.hold == $k as u32 + 1 {
                            m.named = true;
                        }
                    }
                }
            }};
        }
        let top = fib.frames.len().saturating_sub(1);
        for v in extra {
            put!(v, top, false);
        }
        let mut end = fib.stack.len();
        let mut k = fib.frames.len();
        while k > 0 && unfound > 0 {
            k -= 1;
            let fr = &fib.frames[k];
            let base = if k == 0 { 0 } else { fr.base.min(end) };
            for v in &fib.stack[base..end] {
                put!(v, k, false);
            }
            end = base;
            for v in fib.locals_of(k).iter().chain(fib.args_of(k).iter()).chain([&fr.src, &fr.usr, &fr.dot]) {
                put!(v, k, true);
            }
            if let Some(l) = fr.args_list() {
                put!(&Value::List(l), k, true);
            }
            // The Cache and key registers are named places too: every write to them goes through `set_cache` / `set_cache_key`
            // (or a `store_var` that lets go of the old value), so a value kept for one is looked at again only when it changes.
            for v in [&fr.cache, &fr.cache_key] {
                put!(v, k, true);
            }
            for v in std::iter::once(&fr.eval).chain(fr.saved().0.iter()).chain(fr.saved().1.iter()) {
                put!(v, k, false);
            }
            if let RetMode::PushValue(v) = &fr.mode {
                put!(v, k, false);
            }
            if unfound == 0 || k == 0 {
                break;
            }
            // Frame k - 1 has been frozen since frame k was pushed: a candidate made since cannot be there or further down.
            let p = fr.pushed_at;
            let rc = &host.lists().rc;
            let older = cands.iter().any(|c| {
                let (m, born) = match c {
                    Value::Obj(o) => (mo.get(o.0 as usize), rc.obj_born.get(o.0 as usize)),
                    Value::List(l) => (ml.get(l.0 as usize), rc.list_born.get(l.0 as usize)),
                    _ => (None, None),
                };
                m.is_some_and(|m| m.epoch == e && m.state == MARK_CANDIDATE) && born.copied().unwrap_or(0) < p
            });
            if !older {
                self.lifetime.scan_stops += 1;
                break;
            }
        }
        let _ = (&mut mo, &mut ml);
        self.lifetime.scanned += scanned;
        cands.len() - unfound
    }

    /// The reclaim pass: destroy every object and list in the zero table (and every kept entry whose holder frame may have changed)
    /// that the heap does not count and the running fiber does not hold. An object's `Del()` runs first (DreamDaemon calls it
    /// when an object is collected); what a freed holder held is released and taken in a further round, last held first. Runs
    /// only at nest 0 (an instruction boundary of the outermost interpreter loop, or a point inside an instruction before it
    /// pops anything): a host built-in that called into DM may hold popped values no stack shows. `extra` are values the caller
    /// holds outside the fiber (a finished fiber's result).
    pub(crate) fn reclaim<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, extra: &[Value]) {
        if self.nest != 0 {
            // A nested run: the pass waits for the outermost loop (`due` stays set for it).
            return;
        }
        host.lists().rc.due = false;
        if !host.collects() {
            return;
        }
        // Read once: reclaim runs often, and an environment read takes a process-wide lock.
        static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let trace = *TRACE.get_or_init(|| std::env::var_os("BVM_RC_KEEP_TRACE").is_some());
        let top = fib.frames.len().saturating_sub(1);
        // Kept entries whose holder is the running frame (or a frame that returned) are looked at again; the rest stay kept.
        // The table's buffer becomes the work list and the spare one the table (no allocation per pass).
        let spare = std::mem::take(&mut self.rc_spare);
        let mut work = std::mem::replace(&mut host.lists().rc.zero, spare);
        self.counters.rc_work[0] += 1;
        self.counters.rc_work[3] += self.rc_kept_list.len() as u64;
        let mut i = 0;
        while i < self.rc_kept_list.len() {
            let v = &self.rc_kept_list[i];
            let m = match v {
                Value::Obj(o) => self.rc_marks_obj.get_mut(o.0 as usize),
                Value::List(l) => self.rc_marks_list.get_mut(l.0 as usize),
                _ => None,
            };
            match m {
                // Held by a frame under the running one (frozen), or by a named place of the running frame (a write to it lets
                // go of the old value, which clears `live`): it stays kept.
                Some(m) if m.live && ((m.hold as usize) <= top || (m.named && m.hold as usize == top + 1)) && fib.frames.len() > 0 => i += 1,
                Some(m) => {
                    m.live = false;
                    m.listed = false;
                    work.push(self.rc_kept_list.swap_remove(i));
                }
                None => {
                    work.push(self.rc_kept_list.swap_remove(i));
                }
            }
        }
        self.kept_depth = 0;
        for v in &self.rc_kept_list {
            let m = match v {
                Value::Obj(o) => self.rc_marks_obj.get(o.0 as usize),
                Value::List(l) => self.rc_marks_list.get(l.0 as usize),
                _ => None,
            };
            if let Some(m) = m.filter(|m| !m.named) {
                self.kept_depth = self.kept_depth.max(m.hold as usize);
            }
        }
        // Freed depth first, last held first, as DreamDaemon does (`lt_chain`): what a freed value held is decided (one scan for
        // the lot) and freed before the freed value's siblings.
        self.counters.rc_work[2] += work.len() as u64;
        let mut stack = if work.len() == 1 && extra.is_empty() && !trace {
            // The common pass: one value let go (a local overwritten, a frame returned). Decided without the batch machinery.
            let v = work.pop().unwrap_or(Value::Null);
            if self.decide_one(host, fib, &v) {
                work.push(v);
            }
            work
        } else {
            self.counters.rc_work[1] += 1;
            self.decide_batch(host, fib, work, extra, trace, true)
        };
        while let Some(v) = stack.pop() {
            let alive = match &v {
                Value::Obj(o) => host.lists().rc.obj_refs(*o) == 0 && !host.is_free(*o),
                Value::List(l) => host.lists().rc.list_refs(*l) == 0 && host.lists().exists(*l),
                _ => false,
            };
            if !alive {
                // Counted again (a `Del()` that ran meanwhile stored it) or gone.
                continue;
            }
            match v {
                Value::Obj(o) => self.collect_object(host, o),
                Value::List(l) => self.free_list(host, l),
                _ => {}
            }
            if !host.lists().rc.zero.is_empty() {
                let more = std::mem::take(&mut host.lists().rc.zero);
                let free = self.decide_batch(host, fib, more, extra, trace, false);
                stack.extend(free);
            }
        }
        stack.clear();
        self.rc_spare = stack;
        host.lists().rc.due = false;
        self.rc_fiber = fib.uid;
    }

    /// [`Vm::decide_batch`] for a pass with one value and no extra roots: true when nothing holds it (the caller frees it), else
    /// it is kept for the innermost frame that holds it, as the batch would.
    fn decide_one<H: Host>(&mut self, host: &mut H, fib: &Fiber, v: &Value) -> bool {
        let rc = &host.lists().rc;
        let (live, born) = match v {
            Value::Obj(o) => (rc.obj_refs(*o) == 0 && !host.is_free(*o), host.lists().rc.obj_born.get(o.0 as usize).copied().unwrap_or(0)),
            Value::List(l) => {
                if rc.list_refs(*l) != 0 {
                    (false, 0)
                } else if !host.lists().exists(*l) {
                    host.lists().release_id(*l);
                    (false, 0)
                } else {
                    (true, host.lists().rc.list_born.get(l.0 as usize).copied().unwrap_or(0))
                }
            }
            _ => (false, 0),
        };
        if !live {
            self.lifetime.reclaims_cheap += 1;
            return false;
        }
        self.lifetime.reclaims += 1;
        let holder = self.find_holder(fib, v, born);
        let m = match (v, holder.is_some()) {
            (Value::Obj(o), _) if (o.0 as usize) < self.rc_marks_obj.len() => &mut self.rc_marks_obj[o.0 as usize],
            (Value::List(l), _) if (l.0 as usize) < self.rc_marks_list.len() => &mut self.rc_marks_list[l.0 as usize],
            // Never marked and not held: nothing to record.
            (_, false) => return true,
            _ => {
                // First kept: make its mark (a later batch pass sees a fresh epoch either way).
                self.mark_candidate(v, 0);
                match v {
                    Value::Obj(o) => &mut self.rc_marks_obj[o.0 as usize],
                    Value::List(l) => &mut self.rc_marks_list[l.0 as usize],
                    _ => return false,
                }
            }
        };
        match holder {
            Some((k, named)) => {
                m.state = MARK_FOUND;
                m.hold = k as u32 + 1;
                m.named = named;
                m.live = true;
                if !named {
                    self.kept_depth = self.kept_depth.max(k + 1);
                }
                self.lifetime.kept_by_temporaries += 1;
                if !m.listed {
                    m.listed = true;
                    self.rc_kept_list.push(v.clone());
                }
                false
            }
            None => {
                m.live = false;
                true
            }
        }
    }

    /// The innermost frame of `fib` holding `v` (made at clock `born`) and whether a named place of that frame holds it, as
    /// [`Vm::scan_fiber`] finds it for one candidate (the same order and the same early stop).
    fn find_holder(&mut self, fib: &Fiber, v: &Value, born: u64) -> Option<(usize, bool)> {
        // The value as (is a list, id): one integer compare per place.
        let want = match v {
            Value::Obj(o) => (false, o.0),
            Value::List(l) => (true, l.0),
            _ => return None,
        };
        #[inline(always)]
        fn is(x: &Value, want: (bool, u32)) -> bool {
            match x {
                Value::Obj(o) => !want.0 && o.0 == want.1,
                Value::List(l) => want.0 && l.0 == want.1,
                _ => false,
            }
        }
        let mut scanned = 0u64;
        let mut end = fib.stack.len();
        let mut k = fib.frames.len();
        let mut out = None;
        while k > 0 {
            k -= 1;
            let fr = &fib.frames[k];
            let base = if k == 0 { 0 } else { fr.base.min(end) };
            let slots = &fib.stack[base..end];
            let mut found = false;
            for x in slots {
                found |= is(x, want);
            }
            end = base;
            let mut named = is(&fr.src, want) || is(&fr.usr, want) || is(&fr.dot, want) || is(&fr.cache, want) || is(&fr.cache_key, want);
            for x in fib.locals_of(k).iter().chain(fib.args_of(k).iter()) {
                named |= is(x, want);
            }
            named |= want.0 && fr.args_list().is_some_and(|a| a.0 == want.1);
            scanned += (slots.len() + fr.nlocals as usize + fr.nargs as usize + 6) as u64;
            if named {
                out = Some((k, true));
                break;
            }
            found = found
                || is(&fr.eval, want)
                || fr.saved().0.iter().any(|x| is(x, want))
                || fr.saved().1.iter().any(|x| is(x, want))
                || matches!(&fr.mode, RetMode::PushValue(x) if is(x, want));
            if found {
                out = Some((k, false));
                break;
            }
            if k == 0 {
                break;
            }
            if born >= fr.pushed_at {
                self.lifetime.scan_stops += 1;
                break;
            }
        }
        self.lifetime.scanned += scanned;
        out
    }

    /// One batch of a reclaim pass: drop what the heap counts again (or is gone), scan the running fiber for the rest, put what
    /// it holds on the kept list, and give back what nothing holds, in table order (the caller frees from the end).
    fn decide_batch<H: Host>(&mut self, host: &mut H, fib: &Fiber, mut work: Vec<Value>, extra: &[Value], trace: bool, first: bool) -> Vec<Value> {
        let mut n = 0;
        for i in 0..work.len() {
            let live = match &work[i] {
                Value::Obj(o) => host.lists().rc.obj_refs(*o) == 0 && !host.is_free(*o),
                Value::List(l) => {
                    if host.lists().rc.list_refs(*l) != 0 {
                        false
                    } else if !host.lists().exists(*l) {
                        host.lists().release_id(*l);
                        false
                    } else {
                        true
                    }
                }
                _ => false,
            };
            if live {
                work.swap(n, i);
                n += 1;
            }
        }
        work.truncate(n);
        if work.is_empty() {
            if first {
                self.lifetime.reclaims_cheap += 1;
            }
            return work;
        }
        self.lifetime.reclaims += 1;
        self.rc_epoch = self.rc_epoch.wrapping_add(1).max(1);
        let e = self.rc_epoch;
        let mut cands = std::mem::take(&mut self.rc_cands);
        cands.clear();
        for v in work.drain(..) {
            if self.mark_candidate(&v, e) {
                cands.push(v);
            }
        }
        if trace {
            eprintln!("[rc-reclaim] {cands:?} at {}", fib.frames.last().map(|f| format!("{} pc {}", self.proc_label(f.proc), f.pc)).unwrap_or_default());
        }
        self.scan_fiber(host, fib, &cands, extra, e);
        let mut free = work;
        for v in cands.drain(..) {
            let m = match &v {
                Value::Obj(o) => self.rc_marks_obj.get_mut(o.0 as usize),
                Value::List(l) => self.rc_marks_list.get_mut(l.0 as usize),
                _ => None,
            };
            let Some(m) = m else { continue };
            if m.state == MARK_FOUND {
                m.live = true;
                if !m.named {
                    // Held by a temporary only: a statement of that frame (or one under it) may let go of it unseen.
                    self.kept_depth = self.kept_depth.max(m.hold as usize);
                }
                self.lifetime.kept_by_temporaries += 1;
                let list = !m.listed;
                m.listed = true;
                if trace {
                    eprintln!("[rc-keep] {v:?} kept: {}", self.temporary_holder(fib, &v));
                }
                if list {
                    self.rc_kept_list.push(v);
                }
            } else {
                m.live = false;
                free.push(v);
            }
        }
        self.rc_cands = cands;
        free
    }

    /// The kept list's length (`[live]` lines): zero-count values the running fiber holds.
    pub fn kept_len(&self) -> usize {
        self.rc_kept_list.len()
    }

    /// The fiber about to run (at nest 0) is not the one the kept list describes: every kept entry is looked at again by the next
    /// pass (one a parked fiber holds is counted by then, and leaves at the cheap filter).
    pub(crate) fn requeue_kept<H: Host>(&mut self, host: &mut H, fib: &Fiber) {
        if self.nest != 0 || (self.rc_fiber == fib.uid && fib.uid != 0) {
            return;
        }
        self.rc_fiber = fib.uid;
        self.kept_depth = 0;
        let rc = &mut host.lists().rc;
        for v in self.rc_kept_list.drain(..) {
            let m = match &v {
                Value::Obj(o) => self.rc_marks_obj.get_mut(o.0 as usize),
                Value::List(l) => self.rc_marks_list.get_mut(l.0 as usize),
                _ => None,
            };
            if let Some(m) = m {
                m.live = false;
                m.listed = false;
            }
            rc.zero.push(v);
        }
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
        if let Some(l) = if self.vars_lists.is_empty() { None } else { self.vars_lists.get(&o).copied() } {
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

    /// `refcount(x)`: the counted places that hold `x` plus what the running fiber holds (its frames' places, its stack and
    /// registers; the argument itself was popped). A `vars` list is also held by its object's cache of it (DreamDaemon: host
    /// corpus `lt_refcount_places`, "vars list 2").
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
            Self::each_frame_value(fib, true, |t, _, _| {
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

/// Which frame place [`Vm::store_frame_place`] writes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FramePlace {
    Dot,
    Src,
    Usr,
}
