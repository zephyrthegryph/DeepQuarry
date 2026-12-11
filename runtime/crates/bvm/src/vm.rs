//! The interpreter: fibers, frames and the instruction loop.
//!
//! A [`Fiber`] is one DM thread (a call stack plus a value stack). [`Vm::run`]
//! executes it until it finishes, sleeps (returns [`Outcome::Sleep`]), or
//! uses up its instruction budget. Nothing here ever blocks: `sleep` and the
//! end of a budget are returned to the caller, which owns the clock
//! (see [`crate::Scheduler`]). `spawn` blocks queue a child fiber in
//! [`Fiber::spawned`].

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::Arc;

use rustydream_image::{Const, Insn, Operand, ProcId, ProcOwner, ProgramImage, StrId, TypeId, Value as ImgValue};

use crate::host::Host;
use crate::ids::{ListId, ObjId};
use crate::ops::{self, Count};
use crate::value::{Text, Value};

/// How a fiber stopped running.
/// How often a fiber parked on a host answer looks for it (ticks).
pub const PARK_POLL_TICKS: f32 = 1.0;

#[derive(Debug)]
pub enum Outcome {
    /// The outermost proc returned.
    Done(Value),
    /// `sleep(delay)`: run again after `delay` ticks.
    Sleep(f32),
    /// The instruction budget ran out; run again whenever.
    Yield,
}

/// A fiber's suspended native stack ([`Fiber::native`]): the coroutine, where its slice's result lands, and the fiber it runs.
pub(crate) struct NativeStack {
    co: crate::stack::Coroutine,
    out: std::rc::Rc<std::cell::RefCell<Option<Result<Outcome, VmError>>>>,
    at: *const Fiber,
}

impl std::fmt::Debug for NativeStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NativeStack")
    }
}

/// How [`Vm::run_loop`] ended: the fiber finished, slept or yielded, or (with a floor) has fewer frames than the floor
/// (`true`: a trap was settled there, the frame on top goes on at its pc; `false`: the frame returned, its value given).
pub(crate) enum Exit {
    Out(Outcome),
    Below(bool),
}

/// [`Vm::wake_fiber`]: run on (`true`: frames at the top ended, their `src` deleted), sleep on, or the fiber is done.
pub(crate) enum Woken {
    Run(bool),
    Sleep(f32),
    Done(Value),
}

/// What [`Vm::end_frame`] leaves: the fiber is done with this value, or the caller receives this (`None`: the call's value is
/// discarded).
pub(crate) enum Ended {
    Done(Value),
    Gives(Option<Value>),
}

/// A fatal error: the fiber is dead.
#[derive(Clone, Debug)]
pub struct VmError {
    pub message: String,
    pub proc: Option<ProcId>,
    pub pc: usize,
    /// The opcode when the error is "not implemented".
    pub unimplemented: Option<u32>,
}

impl std::fmt::Display for VmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (proc {:?}, pc {})", self.message, self.proc.map(|p| p.0), self.pc)
    }
}

impl std::error::Error for VmError {}

/// An error raised while executing one instruction.
#[derive(Debug)]
pub enum Trap {
    /// A DM runtime error: catchable by `try`/`catch`.
    Runtime(String),
    /// A thrown value (`throw`).
    Throw(Value),
    /// An opcode the interpreter does not implement.
    Unimplemented(u32),
    /// A native body's raised trap is settled ([`crate::aot::settle_trap`]) or its callee stopped: the frames above depth `d`
    /// are gone, and the frame at depth `d` (the fiber's `d`-th frame) goes on at its `pc` with its stack as it is.
    Resume(u32),
    /// The fiber was killed while a native body slept: unwind, touching nothing.
    Cancel,
    /// A fatal error settled under a native body: the fiber is dead.
    Fatal(Box<VmError>),
}

impl From<String> for Trap {
    fn from(s: String) -> Self {
        Trap::Runtime(s)
    }
}

/// Executed-instruction and unimplemented-opcode counters.
#[derive(Clone, Debug, Default)]
pub struct Counters {
    /// Instructions run by opcode (index = opcode); counted by the profiling loop only (`BVM_PROFILE=1`).
    pub executed: Vec<u64>,
    /// Sampled time (ns) and sample count by opcode, one instruction in 64 timed (`BVM_PROFILE=1`).
    pub op_nanos: Vec<(u64, u64)>,
    /// Heap allocations made while each opcode ran, every instruction counted (`BVM_PROFILE=1` with a counting allocator,
    /// [`ALLOCATIONS`]; host built-ins and the procs a call runs synchronously included).
    pub op_allocs: Vec<u64>,
    /// Lists made while each opcode ran (`BVM_PROFILE=1` with the counting allocator; [`LISTS_MADE`]).
    pub op_lists: Vec<u64>,
    /// Sampled time (ns) by the proc running the timed instruction (`BVM_PROFILE=1`): self time, host calls included.
    pub proc_nanos: HashMap<u32, u64>,
    /// Calls by proc (`BVM_PROFILE=1`): frames pushed, sync calls included.
    pub proc_calls: HashMap<u32, u64>,
    /// Sampled time (ns) and samples of GetVar/SetVar by variable kind (`BVM_PROFILE=1`): `("GetVar", "src.field")` and so on.
    pub var_nanos: BTreeMap<(&'static str, &'static str), (u64, u64)>,
    /// Sampled time (ns) and samples of field writes (`x.f = v`, `src.f = v`) by field name (`BVM_PROFILE=1`).
    pub field_write_nanos: HashMap<StrId, (u64, u64)>,
    pub unimplemented: BTreeMap<u32, u64>,
    /// Host-class opcodes forwarded to [`Host::builtin`].
    pub host_calls: BTreeMap<u32, u64>,
    /// Runtime errors by site: `(proc index, pc, caller proc index or u32::MAX, message)` -> count.
    pub errors: BTreeMap<(u32, usize, u32, String), u64>,
    /// Field cache counts (`fieldic.rs`): read hit, read miss, read by name (no slot), write hit, write miss, write by name.
    pub field_ic: [u64; 6],
    /// Field cache entries replaced by another site (direct-mapped collisions).
    pub field_ic_evictions: u64,
    /// Reclaim passes (`lifetime.rs`): `[passes, passes through decide_batch, values decided, kept entries looked at]` (aot-3:
    /// the boot report compares the reclaim work of two runs).
    pub rc_work: [u64; 4],
    /// `BVM_PROFILE=1`: (hits, misses) by site (the `VarRef::Field` node's address); hits move here when an entry is replaced.
    pub ic_sites: crate::fxhash::FxHashMap<usize, (u64, u64)>,
    /// `BVM_PROFILE=1`: field reads served by name (a cache miss or a site with no slot), by variable name.
    pub field_slow_names: HashMap<StrId, u64>,
    /// `BVM_PROFILE=1`: instructions run by (proc index, decoded form's tag [`crate::aot::fast_tag`], opcode), so the forms a
    /// set of procs runs can be ranked (aot-5: the boot report writes them to `BVM_PROFILE_OPS`).
    pub proc_ops: crate::fxhash::FxHashMap<(u32, u8, u16), u64>,
}

#[derive(Clone, Debug)]
pub(crate) enum RetMode {
    Push,
    Discard,
    PushValue(Value),
}

#[derive(Clone, Debug)]
pub(crate) struct IterState {
    pub items: Vec<Value>,
    pub pos: usize,
    /// For key/value iteration: the list the pairs come from.
    pub pairs: Option<ListId>,
    pub last: Value,
    /// IterLoad's category filter from the loop variable's declared type (mob 1, obj 2, turf 32, area 256; 0 none): items of
    /// another category are skipped. A subtype filter below the category is a separate `istype()` the compiler emits.
    pub mask: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct TryFrame {
    pub start: usize,
    pub handler: usize,
    pub stack_len: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub proc: ProcId,
    pub pc: usize,
    /// Where the frame's locals start in the fiber's slot region ([`Fiber::slots`]); its `nargs` arguments follow its `nlocals`
    /// locals, and the next frame's slots follow them (aot-10: one frame shape, no vector per call).
    pub slots: u32,
    pub nlocals: u32,
    pub nargs: u32,
    pub passed: u32,
    pub flag: bool,
    pub src: Value,
    pub usr: Value,
    pub dot: Value,
    pub cache: Value,
    pub cache_key: Value,
    pub eval: Value,
    pub base: usize,
    pub mode: RetMode,
    /// The frame clock tick at which this frame was pushed ([`crate::list::Counts::clock`]): the frame under it has been frozen
    /// since, so it holds nothing made at this tick or later.
    pub pushed_at: u64,
    /// What few frames use (an `args` list, the register save stacks, loops, `try`): made on first use ([`Frame::cold`]).
    pub cold: Option<Box<Cold>>,
}

/// The parts of a frame most calls never touch (aot-10), out of line so a frame is small to push and pop.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cold {
    pub args_list: Option<ListId>,
    pub cache_saved: Vec<Value>,
    pub key_saved: Vec<Value>,
    pub iter: Option<IterState>,
    pub iter_saved: Vec<Option<IterState>>,
    pub tries: Vec<TryFrame>,
}

impl Frame {
    /// The frame's cold part, made on first use (from `pool`, [`Vm::cold_pool`]).
    #[inline]
    pub(crate) fn cold(&mut self, pool: &mut Vec<Box<Cold>>) -> &mut Cold {
        self.cold.get_or_insert_with(|| pool.pop().unwrap_or_default())
    }

    #[inline]
    pub(crate) fn args_list(&self) -> Option<ListId> {
        self.cold.as_ref().and_then(|c| c.args_list)
    }

    #[inline]
    pub(crate) fn has_tries(&self) -> bool {
        self.cold.as_ref().is_some_and(|c| !c.tries.is_empty())
    }

    #[inline]
    pub(crate) fn iter(&mut self) -> Option<&mut IterState> {
        self.cold.as_mut().and_then(|c| c.iter.as_mut())
    }

    /// The register save stacks (cache, then key), empty when the frame has none.
    #[inline]
    pub(crate) fn saved(&self) -> (&[Value], &[Value]) {
        match &self.cold {
            Some(c) => (&c.cache_saved, &c.key_saved),
            None => (&[], &[]),
        }
    }
}

/// One DM thread. A fiber that may hold a suspended native stack is kept boxed (`Box<Fiber>`, as the schedulers keep it): the
/// stack points at it, so it must not move while suspended ([`Vm::run`] checks).
#[derive(Debug, Default)]
pub struct Fiber {
    /// Its native stack, when a native body suspended on it (aot-10): resumed by the next [`Vm::run`]. First, so it is dropped
    /// (the stack cancelled and unwound) while the frames it points at are still there.
    pub(crate) native: Option<NativeStack>,
    pub(crate) frames: Vec<Frame>,
    /// Every frame's locals and arguments, outermost first ([`Frame::slots`]).
    pub(crate) slots: Vec<Value>,
    pub(crate) stack: Vec<Value>,
    /// Fibers created by `spawn` since the last call to [`Fiber::take_spawned`]:
    /// `(delay in ticks, fiber)`.
    pub spawned: Vec<(f32, Box<Fiber>)>,
    /// Unique per fiber (0 for one made with `Default`): keys the `refcount()` frame cache.
    pub(crate) uid: u64,
    /// The fiber is not running: its value stack and its frames' registers are counted as places ([`Vm::park`]).
    pub(crate) parked: bool,
    /// A host park token ([`Host::take_park`]): the fiber waits for its answer, which replaces the top of its stack.
    pub(crate) waiting: Option<u64>,
}

impl Fiber {
    pub fn take_spawned(&mut self) -> Vec<(f32, Box<Fiber>)> {
        std::mem::take(&mut self.spawned)
    }
    /// The frames of the fiber, innermost last: `(proc, pc)` (what it is doing now).
    pub fn backtrace(&self) -> Vec<(ProcId, usize)> {
        self.frames.iter().map(|f| (f.proc, f.pc)).collect()
    }
    pub fn is_finished(&self) -> bool {
        self.frames.is_empty()
    }

    /// Frame `k`'s locals.
    #[inline]
    pub(crate) fn locals_of(&self, k: usize) -> &[Value] {
        let f = &self.frames[k];
        let s = f.slots as usize;
        &self.slots[s..s + f.nlocals as usize]
    }

    /// Frame `k`'s arguments.
    #[inline]
    pub(crate) fn args_of(&self, k: usize) -> &[Value] {
        let f = &self.frames[k];
        let s = f.slots as usize + f.nlocals as usize;
        &self.slots[s..s + f.nargs as usize]
    }

    /// The running frame's local `i`.
    #[inline]
    pub(crate) fn local(&self, i: usize) -> Option<&Value> {
        let f = self.frames.last()?;
        if i < f.nlocals as usize { self.slots.get(f.slots as usize + i) } else { None }
    }

    /// The running frame's argument `i`.
    #[inline]
    pub(crate) fn arg(&self, i: usize) -> Option<&Value> {
        let f = self.frames.last()?;
        if i < f.nargs as usize { self.slots.get(f.slots as usize + f.nlocals as usize + i) } else { None }
    }

    #[inline]
    pub(crate) fn local_mut(&mut self, i: usize) -> Option<&mut Value> {
        let f = self.frames.last()?;
        if i < f.nlocals as usize { self.slots.get_mut(f.slots as usize + i) } else { None }
    }

    #[inline]
    pub(crate) fn arg_mut(&mut self, i: usize) -> Option<&mut Value> {
        let f = self.frames.last()?;
        if i < f.nargs as usize { self.slots.get_mut(f.slots as usize + f.nlocals as usize + i) } else { None }
    }

    /// The running frame's local `i`, the frame grown to hold it (null) if it has fewer.
    pub(crate) fn local_grown(&mut self, i: usize) -> &mut Value {
        let f = self.frames.last_mut().expect("no frame");
        if i >= f.nlocals as usize {
            // The running frame's slots end the region: its arguments move up.
            let at = f.slots as usize + f.nlocals as usize;
            let more = i + 1 - f.nlocals as usize;
            self.slots.splice(at..at, std::iter::repeat_n(Value::Null, more));
            f.nlocals = (i + 1) as u32;
        }
        let at = f.slots as usize + i;
        &mut self.slots[at]
    }

    /// The running frame's argument `i`, the frame grown to hold it (null) if it has fewer.
    pub(crate) fn arg_grown(&mut self, i: usize) -> &mut Value {
        let f = self.frames.last_mut().expect("no frame");
        let at = f.slots as usize + f.nlocals as usize;
        if i >= f.nargs as usize {
            self.slots.resize(at + i + 1, Value::Null);
            f.nargs = (i + 1) as u32;
        }
        &mut self.slots[at + i]
    }

    /// The running frame and its locals and arguments, borrowed apart.
    #[inline]
    pub(crate) fn top_parts(&mut self) -> (&mut Frame, &mut [Value], &mut [Value]) {
        let f = self.frames.last_mut().expect("no frame");
        let (s, nl, na) = (f.slots as usize, f.nlocals as usize, f.nargs as usize);
        let (locals, args) = self.slots[s..s + nl + na].split_at_mut(nl);
        (f, locals, args)
    }

    /// Pops the running frame; its slots go too (the caller has let go of what they held).
    #[inline]
    pub(crate) fn pop_frame(&mut self) -> Option<Frame> {
        let f = self.frames.pop()?;
        self.slots.truncate(f.slots as usize);
        Some(f)
    }
}

pub struct Vm {
    pub image: Arc<ProgramImage>,
    pub globals: Vec<Value>,
    pub counters: Counters,
    texts: Vec<Option<Text>>,
    proc_cache: crate::fxhash::FxHashMap<(TypeId, StrId), Option<ProcId>>,
    /// The override a verb called as a proc reaches on a type (`verb_override`).
    verb_override_cache: crate::fxhash::FxHashMap<(TypeId, ProcId), ProcId>,
    rng: crate::rng::Mt,
    pub(crate) regexes: crate::fxhash::FxHashMap<ObjId, crate::regexvm::RegexObj>,
    /// The field cache (`fieldic.rs`).
    pub(crate) field_ic: Vec<crate::fieldic::IcEntry>,
    /// Pre-decoded code by proc (`fastcode.rs`), built on first run.
    pub(crate) fast: Vec<Option<Arc<[crate::fastcode::Fast]>>>,
    pub(crate) regex_ty: Option<TypeId>,
    /// `/mob`, `/obj`, `/turf`, `/area`: the categories of an iteration filter ([`IterState::mask`]).
    pub(crate) category_roots: [Option<TypeId>; 5],
    /// `/image`: its constructor is the built-in `image()` (named arguments), not the inherited `/datum/New`.
    pub(crate) image_ty: Option<TypeId>,
    type_paths: Option<HashMap<Vec<u8>, TypeId>>,
    pub max_depth: usize,
    pub profile: bool,
    /// BVM_CALL_TRACE=text: every call of a proc whose path contains the text is printed.
    pub call_trace: Option<String>,
    pub(crate) new_name: Option<StrId>,
    str_index: HashMap<Vec<u8>, StrId>,
    /// `/world/proc/x` and `/world/New`: listed in the world proc list, not on a class; they run with `src = world`.
    pub(crate) world_procs: crate::fxhash::FxHashMap<StrId, ProcId>,
    /// `global.vars[name]`: index of each `global`-flagged variable by name (first wins).
    pub(crate) global_names: crate::fxhash::FxHashMap<StrId, usize>,
    /// Names declared `var/global` on some type (bit per string id): an object's variable of such a name is the global itself (`GLOB.x`).
    pub(crate) static_decl_names: Vec<bool>,
    /// [`Vm::static_slot`] answers by (type, name).
    /// `obj.vars` lists by object, and the variable names by type ([`Vm::object_vars`]).
    pub(crate) vars_lists: crate::fxhash::FxHashMap<crate::ids::ObjId, crate::ids::ListId>,
    pub(crate) vars_names: crate::fxhash::FxHashMap<TypeId, (std::sync::Arc<Vec<Value>>, crate::list::SharedIndex)>,
    pub(crate) static_slot_cache: std::cell::RefCell<crate::fxhash::FxHashMap<(TypeId, StrId), Option<usize>>>,
    /// Fibers that left a synchronous nested call (`call_sync`: `new` run by a host built-in, an operator overload, a native
    /// calling DM): the nested proc slept, or spawned. The scheduler takes them (`take_detached`) after each slice and runs them
    /// on the world clock; before this they were dropped or the sleep was spun on with the clock stopped.
    pub detached: Vec<(f32, Box<Fiber>)>,
    /// Bumped by every write to a global (part of the `refcount` cache key).
    pub(crate) globals_gen: u64,
    /// `refcount()`: the references the heap (globals, live objects, the lists they reach) holds, by object or list, valid while
    /// the heap generation it was built at holds. A loop of `refcount()` calls over a quiet heap walks it once, not once a call.
    refcount_cache: Option<RefCountCache>,
    refcount_outer: Option<OuterPart>,
    /// `(hits, rebuilds)` of that cache, for the profile.
    pub refcount_stats: (u64, u64),
    /// Values visited in lists only the running fiber's frames reach, over all `refcount()` calls.
    pub refcount_frame_values: u64,
    /// Count of nested calls that slept, by the proc that was called (`BVM_TRACE_NESTED_SLEEP=1` prints the first ones).
    pub nested_sleeps: HashMap<u32, u64>,
    /// The runtime census cut (`BVM_CENSUS_AT`, default the global proc `unit_test_boot_gate`): the first call of this proc
    /// copies [`Counters::errors`] into [`Vm::errors_at_census`], so a report can group the errors raised before the first test.
    pub census_at: Option<ProcId>,
    pub errors_at_census: Option<BTreeMap<(u32, usize, u32, String), u64>>,
    /// Runtime errors caught by a `try` (by site, as [`Counters::errors`]): DreamDaemon does not call `world.Error` for these.
    pub errors_caught: BTreeMap<(u32, usize, u32, String), u64>,
    /// The proc running the host built-in in progress (host traces name the DM caller of a native call).
    /// The calling frame's `usr` while a host built-in runs (`view()`/`range()` without a centre use it, as DreamDaemon does).
    pub host_usr: Option<crate::ids::ObjId>,
    pub host_caller: Option<ProcId>,
    /// Per proc, the values a new frame starts its locals and its missing arguments with (built at the proc's first call: a
    /// default is a constant, so the frame copies a slice instead of reading the image each call).
    pub(crate) proc_defaults: Vec<Option<ProcDefaults>>,
    /// Emptied local and argument vectors of returned frames, reused by the next frames ([`Vm::take_vec`]): a call allocates
    /// nothing once the pool is warm.
    pub(crate) vec_pool: Vec<Vec<Value>>,
    /// Frames' cold parts given back ([`Vm::recycle_cold`]), for the next frame that needs one ([`Frame::cold`]).
    pub(crate) cold_pool: Vec<Box<Cold>>,
    /// Types numbered in depth-first preorder (`type_pre[t]`, the last number in `t`'s subtree `type_last[t]`): `t` descends from
    /// `of` when `pre[of] <= pre[t] <= last[of]`. `u32::MAX` for a type no root reaches (then [`Vm::is_subtype`] walks parents).
    type_pre: Vec<u32>,
    type_last: Vec<u32>,
    /// The buffer `Format` writes into before the text value is made (kept between instructions: no growth per format).
    text_buf: Vec<u8>,
    /// `call(x, "name")`: the image name a runtime text names ([`Vm::proc_name_id`]), by the text.
    pub(crate) proc_name_cache: crate::fxhash::FxHashMap<Box<[u8]>, Option<StrId>>,
    /// `new` of a type: what it runs, by type ([`crate::calls::NewPlan`]).
    pub(crate) new_plans: Vec<Option<Arc<crate::calls::NewPlan>>>,
    /// Inline caches of the decoded method calls (`fastcode.rs`, [`crate::fastcode::Fast::CallMethod`]): by site, the receiver
    /// type last seen and the proc it ran.
    pub(crate) call_ic: Vec<(u32, u32)>,
    /// Nested interpreter runs in progress ([`Vm::call_sync`]): the reclaim step runs only at 0 (`lifetime.rs`).
    pub(crate) nest: u32,
    /// Sampled call stacks for the boot profile (`BVM_PROFILE=1` with `BVM_PROFILE_STACKS=<dir>`, `stackprof.rs`).
    pub stackprof: Option<Box<crate::stackprof::StackProf>>,
    /// The number of frames at or under which a statement may have let go of something the last pass kept for a temporary only
    /// (a stack value or a register, which change without a store): 0 when nothing is kept for a temporary only.
    pub(crate) kept_depth: usize,
    /// What reclaim passes know of each object and list id (`lifetime.rs`, [`crate::lifetime::Mark`]).
    pub(crate) rc_marks_obj: Vec<crate::lifetime::Mark>,
    pub(crate) rc_marks_list: Vec<crate::lifetime::Mark>,
    /// The number of the last reclaim round (a mark of another number is from an earlier round).
    pub(crate) rc_epoch: u32,
    /// Zero-count objects and lists the last passes found the running fiber holding ([`crate::lifetime::Mark::hold`]): looked at
    /// again when their holder frame runs again or returns, or when another fiber runs ([`Vm::requeue_kept`]).
    pub(crate) rc_kept_list: Vec<Value>,
    /// The fiber the kept list describes.
    pub(crate) rc_fiber: u64,
    /// Buffers a reclaim pass reuses: the table's next buffer, the candidates of a batch.
    pub(crate) rc_spare: Vec<Value>,
    pub(crate) rc_cands: Vec<Value>,
    /// Each type's `Del` proc (`None` not looked up yet).
    pub(crate) del_procs: Vec<Option<Option<ProcId>>>,
    /// What the reclaim step did (`lifetime.rs`).
    pub lifetime: crate::lifetime::LifetimeStats,
    /// Generated native bodies by proc (`aot.rs`, [`Vm::install_aot`]).
    pub(crate) aot: crate::aot::AotState,
    /// The replacement table (`replace.rs`): procs a Rust function runs in place of the DM body.
    pub(crate) repl: crate::replace::Table,
}

/// The constant starting values of a proc's frame ([`Vm::proc_defaults`]).
pub(crate) struct ProcDefaults {
    pub locals: Box<[Value]>,
    pub params: Box<[Value]>,
}

/// Vectors kept in [`Vm::vec_pool`]; a vector larger than [`POOL_VEC_MAX`] is freed instead.
const POOL_MAX: usize = 256;
const POOL_VEC_MAX: usize = 64;

/// Stall watch: a guard thread sets [`DUMP_REQUEST`] when one slice has run too long; the next instruction any running
/// interpreter loop executes (nested calls included) prints its fiber's stack and clears it. [`CURRENT_OP`] is the
/// opcode last started: when no stack is printed, the time is inside that host built-in.
pub static DUMP_REQUEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static CURRENT_OP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Heap allocations counted by a binary whose global allocator calls [`note_allocation`] (bworld's `explore` under
/// `BVM_PROFILE=1`): the profiling loop charges each instruction's allocations to its opcode ([`Counters::op_allocs`]).
pub static ALLOCATIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Lists made ([`crate::list::ListStore::alloc`]) while [`COUNT_ALLOCATIONS`] is set: the profile charges them to the opcode
/// that made them ([`Counters::op_lists`]), the list made for a read (`vars`, `contents`) included.
pub static LISTS_MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Set by that binary when it counts ([`ALLOCATIONS`]).
pub static COUNT_ALLOCATIONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One allocation, for a counting global allocator.
#[inline(always)]
pub fn note_allocation() {
    if COUNT_ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed) {
        ALLOCATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// `refcount()` walks the innermost this many frames on every call; the frames below them are cached ([`Vm::count_frames`]).
const REFCOUNT_INNER_FRAMES: usize = 3;
/// The IterLoad filter bits modelled: mob 1, obj 2, turf 32, area 256 (DreamMaker: `atom` 291, `atom/movable` 3). Other bits are kept
/// unfiltered (no measured meaning).
const ITER_CATEGORIES: u32 = 1 | 2 | 32 | 256;

#[derive(Clone, Default, PartialEq, Eq)]
struct OuterKey {
    gen: (u64, u64),
    fiber: u64,
    frames: Vec<(u32, usize)>,
    stack_end: usize,
}

struct OuterPart {
    key: OuterKey,
    counts: crate::fxhash::FxHashMap<(bool, u32), u32>,
    seen: crate::fxhash::FxHashSet<u32>,
}

/// Fiber ids for the `refcount()` cache (0: none given).
static NEXT_FIBER_UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub(crate) fn fiber_uid() -> u64 {
    NEXT_FIBER_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

struct RefCountCache {
    gen: (u64, u64),
    counts: crate::fxhash::FxHashMap<(bool, u32), u32>,
    seen: crate::fxhash::FxHashSet<u32>,
}

/// Depth-first preorder numbers of the image's types and the last number of each subtree ([`Vm::is_subtype`]).
fn preorder(image: &ProgramImage) -> (Vec<u32>, Vec<u32>) {
    let n = image.types.len();
    let mut children: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut roots = Vec::new();
    for (i, t) in image.types.iter().enumerate() {
        match t.parent {
            Some(p) if p.index() < n && p.index() != i => children[p.index()].push(i as u32),
            _ => roots.push(i as u32),
        }
    }
    let mut pre = vec![u32::MAX; n];
    let mut last = vec![u32::MAX; n];
    let mut next = 0u32;
    // (type, entered): a type is numbered on entry and closed after its children.
    let mut stack: Vec<(u32, bool)> = roots.iter().rev().map(|&r| (r, false)).collect();
    while let Some((t, entered)) = stack.pop() {
        let ti = t as usize;
        if entered {
            last[ti] = next - 1;
            continue;
        }
        if pre[ti] != u32::MAX {
            continue;
        }
        pre[ti] = next;
        next += 1;
        stack.push((t, true));
        for &c in children[ti].iter().rev() {
            stack.push((c, false));
        }
    }
    (pre, last)
}

pub(crate) fn word(insn: &Insn, i: usize) -> u32 {
    match insn.operands.get(i) {
        Some(Operand::Word(w)) => *w,
        Some(Operand::Target(t)) => *t,
        Some(Operand::Proc(p)) => p.0,
        Some(Operand::Str(s)) => s.0,
        _ => 0,
    }
}

pub(crate) fn target(insn: &Insn, i: usize) -> usize {
    match insn.operands.get(i) {
        Some(Operand::Target(t)) => *t as usize,
        _ => usize::MAX,
    }
}

/// What an instruction did (public for generated code, `crate::aot`).
#[doc(hidden)]
pub enum Step {
    Next,
    Sleep(f32),
    Done(Value),
}

impl Vm {
    pub fn new(image: Arc<ProgramImage>) -> Vm {
        let n = image.strings.len();
        let new_name = image.strings.iter().position(|s| s == b"New").map(|i| StrId(i as u32));
        let mut str_index = HashMap::with_capacity(n);
        for (i, s) in image.strings.iter().enumerate() {
            str_index.entry(s.clone()).or_insert(StrId(i as u32));
        }
        let mut vm = Vm {
            globals: Vec::new(),
            counters: Counters::default(),
            texts: vec![None; n],
            proc_cache: Default::default(),
            verb_override_cache: Default::default(),
            rng: crate::rng::Mt::new(5489),
            regexes: Default::default(),
            field_ic: crate::fieldic::new_table(),
            fast: Vec::new(),
            regex_ty: None,
            category_roots: [None; 5],
            image_ty: None,
            type_paths: None,
            // A thread holds at most 200 frames on DreamDaemon 516.1687 (corpus `sp2_recursion_limit_spawned`: a spawned thread
            // reaches 199 calls below its own frame; host `sp2h_recursion_limit`).
            max_depth: 200,
            profile: std::env::var_os("BVM_PROFILE").is_some(),
            call_trace: std::env::var("BVM_CALL_TRACE").ok(),
            new_name,
            str_index,
            world_procs: Default::default(),
            global_names: Default::default(),
            static_decl_names: Vec::new(),
            static_slot_cache: Default::default(),
            vars_lists: Default::default(),
            vars_names: Default::default(),
            detached: Vec::new(),
            globals_gen: 0,
            refcount_cache: None,
            refcount_outer: None,
            refcount_stats: (0, 0),
            refcount_frame_values: 0,
            nested_sleeps: HashMap::new(),
            census_at: None,
            errors_at_census: None,
            errors_caught: BTreeMap::new(),
            host_caller: None,
            host_usr: None,
            proc_defaults: Vec::new(),
            vec_pool: Vec::new(),
            cold_pool: Vec::new(),
            type_pre: Vec::new(),
            type_last: Vec::new(),
            text_buf: Vec::new(),
            proc_name_cache: Default::default(),
            new_plans: Vec::new(),
            call_ic: Vec::new(),
            nest: 0,
            stackprof: if std::env::var_os("BVM_PROFILE").is_some() { crate::stackprof::StackProf::from_env() } else { None },
            kept_depth: 0,
            rc_marks_obj: Vec::new(),
            rc_marks_list: Vec::new(),
            rc_epoch: 0,
            rc_kept_list: Vec::new(),
            rc_fiber: u64::MAX,
            rc_spare: Vec::new(),
            rc_cands: Vec::new(),
            del_procs: Vec::new(),
            lifetime: Default::default(),
            aot: Default::default(),
            repl: Default::default(),
            image,
        };
        (vm.type_pre, vm.type_last) = preorder(&vm.image);
        vm.image_ty = vm.image.types.iter().position(|t| vm.image.string(t.path) == b"/image").map(|i| TypeId(i as u32));
        let by_path = |p: &[u8]| vm.image.types.iter().position(|t| vm.image.string(t.path) == p).map(|i| TypeId(i as u32));
        vm.category_roots = [by_path(b"/mob"), by_path(b"/obj"), by_path(b"/turf"), by_path(b"/area"), by_path(b"/atom/movable")];
        vm.regex_ty = vm.image.types.iter().position(|t| vm.image.string(t.path) == b"/regex").map(|i| TypeId(i as u32));
        let mut world_procs = crate::fxhash::FxHashMap::default();
        for &p in &vm.image.world.global_procs {
            let def = &vm.image.procs[p.index()];
            if let (Some(path), Some(name)) = (def.path, def.name) {
                if vm.image.string(path).starts_with(b"/world/") {
                    world_procs.entry(name).or_insert(p);
                }
            }
        }
        vm.world_procs = world_procs;
        for (i, g) in vm.image.globals.iter().enumerate() {
            if g.flags & 1 != 0 {
                vm.global_names.entry(g.name).or_insert(i);
            }
        }
        vm.static_decl_names = crate::fieldic::static_decl_names(&vm.image);
        let census_name = std::env::var("BVM_CENSUS_AT").unwrap_or_else(|_| "unit_test_boot_gate".to_string());
        // The global proc's path is `/proc/<name>` (its display name has spaces for underscores).
        let census_path = format!("/proc/{census_name}");
        vm.census_at = vm.image.procs.iter().position(|d| d.path.is_some_and(|path| vm.image.string(path) == census_path.as_bytes())).map(|i| ProcId(i as u32));
        if vm.census_at.is_none() && std::env::var_os("BVM_CENSUS_AT").is_some() {
            eprintln!("[census] BVM_CENSUS_AT: no proc {census_path}");
        }
        let defaults: Vec<Const> = vm.image.globals.iter().map(|g| g.default).collect();
        vm.globals = defaults.iter().map(|c| vm.const_value(c)).collect();
        vm
    }

    /// The type whose path is exactly `path` (`new "/icon"(...)` names a type by text).
    pub fn type_by_path(&mut self, path: &[u8]) -> Option<TypeId> {
        if self.type_paths.is_none() {
            let map: HashMap<Vec<u8>, TypeId> =
                self.image.types.iter().enumerate().map(|(i, t)| (self.image.string(t.path).to_vec(), TypeId(i as u32))).collect();
            self.type_paths = Some(map);
        }
        self.type_paths.as_ref().and_then(|m| m.get(path).copied())
    }

    /// The image string spelled like `name` with its underscores written as spaces (or the reverse), when the image has one.
    pub fn alt_spelling(&self, name: StrId) -> Option<StrId> {
        let b = self.image.string(name);
        let other: Vec<u8> = if b.contains(&b'_') {
            b.iter().map(|c| if *c == b'_' { b' ' } else { *c }).collect()
        } else if b.contains(&b' ') {
            b.iter().map(|c| if *c == b' ' { b'_' } else { *c }).collect()
        } else {
            return None;
        };
        self.str_index.get(&other[..]).copied()
    }

    /// The value of the `global`-flagged variable `name` (what `global.vars[name]` reads); `None` when no global has that name.
    pub fn global_get(&self, name: &[u8]) -> Option<Value> {
        let i = *self.global_names.get(&self.find_str(name)?)?;
        self.globals.get(i).cloned()
    }

    /// Write the global `name`; `false` when no global has that name.
    pub fn global_set<H: Host>(&mut self, host: &mut H, name: &[u8], value: Value) -> bool {
        match self.find_str(name).and_then(|id| self.global_names.get(&id).copied()) {
            Some(i) => {
                self.globals_gen += 1;
                infer_note!(host, crate::infercheck::Place::Global(i as u32), &value);
                Vm::store_counted(host, &mut self.globals[i], value);
                true
            }
            None => false,
        }
    }

    pub fn seed(&mut self, seed: u32) {
        self.rng = crate::rng::Mt::new(seed);
    }

    pub(crate) fn rand_u32(&mut self) -> u32 {
        self.rng.next_u32()
    }

    /// A draw in `[0, 1)` in single precision, as BYOND computes it.
    pub fn rand_unit(&mut self) -> f32 {
        self.rand_u32() as f32 / 4_294_967_296.0f32
    }

    #[inline]
    pub fn str_value(&mut self, id: StrId) -> Text {
        if let Some(t) = &self.texts[id.index()] {
            return t.clone();
        }
        let t: Text = Arc::from(self.image.strings[id.index()].as_slice());
        self.texts[id.index()] = Some(t.clone());
        t
    }

    pub fn const_value(&mut self, c: &Const) -> Value {
        match c {
            Const::Null => Value::Null,
            Const::Number(bits) => Value::Num(f32::from_bits(*bits)),
            Const::Str(s) => Value::Str(self.str_value(*s)),
            Const::Resource(r) => Value::Res(*r),
            Const::Type { tag, ty } => Value::Type { tag: *tag, ty: *ty },
            Const::Primitive(t) => Value::Prim(*t),
            Const::Proc(p) => Value::Proc(*p),
            Const::Instance(i) => Value::Inst(i.0),
            Const::Hidden(_) => Value::Null,
            Const::GlobalVars(_) => Value::GlobalVars,
        }
    }

    pub(crate) fn img_value(&mut self, v: &ImgValue) -> Value {
        self.const_value(&v.constant)
    }

    /// Display text of a value as `"[v]"` prints it.
    pub fn to_text<H: Host>(&mut self, host: &mut H, v: &Value) -> Vec<u8> {
        match v {
            Value::Null => Vec::new(),
            Value::Num(n) => crate::value::format_number(*n).into_bytes(),
            Value::Str(s) => s.to_vec(),
            Value::Obj(o) => {
                if let Some(Value::Str(s)) = self.regex_get(*o, b"name") {
                    return s.to_vec();
                }
                if let Ok(Some(Value::Str(s))) = self.user_proc(host, v, b"operator\"\"", vec![]) {
                    return s.to_vec();
                }
                host.obj_text(*o)
            }
            Value::List(_) => b"/list".to_vec(),
            Value::Type { ty, .. } => self.image.string(self.image.types[ty.index()].path).to_vec(),
            Value::Prim(40) => b"/list".to_vec(),
            Value::Prim(36) => b"/savefile".to_vec(),
            Value::Prim(39) => b"/file".to_vec(),
            Value::Prim(59) => b"/client".to_vec(),
            Value::Prim(_) => Vec::new(),
            Value::Proc(p) => self.image.procs[p.index()].path.map(|s| self.image.string(s).to_vec()).unwrap_or_default(),
            // A resource prints its path (`universal_icon` checks `length("[icon_file]")`; host corpus `resource_text`).
            Value::Res(r) => host.res_text(*r).unwrap_or_default(),
            Value::Inst(_) | Value::Hidden(_) | Value::GlobalVars => Vec::new(),
        }
    }

    /// The names `for(k in global.vars)` visits: the declared globals in image order
    /// (host corpus `global_vars_iterate`).
    pub(crate) fn global_var_names(&self) -> Vec<Value> {
        let mut slots: Vec<(usize, StrId)> = self.global_names.iter().map(|(n, i)| (*i, *n)).collect();
        slots.sort_unstable_by_key(|(i, _)| *i);
        slots.into_iter().map(|(_, n)| Value::bytes(self.image.string(n))).collect()
    }

    /// The interned string with these bytes, if the image has one.
    pub fn find_str(&self, bytes: &[u8]) -> Option<StrId> {
        if let Some(id) = self.str_index.get(bytes) {
            return Some(*id);
        }
        // The `.dmb` keeps proc names with underscores written as spaces.
        if bytes.contains(&b'_') {
            let spaced: Vec<u8> = bytes.iter().map(|b| if *b == b'_' { b' ' } else { *b }).collect();
            return self.str_index.get(&spaced[..]).copied();
        }
        None
    }

    /// The proc of the `world` object named `name` (`/world/proc/Genesis`, `/world/New`).
    pub fn find_world_proc(&self, name: &[u8]) -> Option<ProcId> {
        let id = self.find_str(name)?;
        self.world_procs.get(&id).copied()
    }

    /// The global proc named `name`.
    pub fn find_global_proc(&self, name: &[u8]) -> Option<ProcId> {
        let mut want = b"/proc/".to_vec();
        want.extend_from_slice(name);
        let id = self.find_str(&want)?;
        self.image
            .procs
            .iter()
            .position(|p| !matches!(p.owner, ProcOwner::Type(_)) && p.path == Some(id) && !p.is_verb)
            .map(|i| ProcId(i as u32))
    }

    /// The type chain of `ty`, leaf first.
    pub fn type_chain(&self, ty: TypeId) -> Vec<TypeId> {
        let mut out = vec![ty];
        let mut cur = ty;
        while let Some(p) = self.image.types[cur.index()].parent {
            if out.contains(&p) {
                break;
            }
            out.push(p);
            cur = p;
        }
        out
    }

    pub fn is_subtype(&self, ty: TypeId, of: TypeId) -> bool {
        if let (Some(&p), Some(&lo), Some(&hi)) = (self.type_pre.get(ty.index()), self.type_pre.get(of.index()), self.type_last.get(of.index())) {
            if p != u32::MAX && lo != u32::MAX {
                return lo <= p && p <= hi;
            }
        }
        let mut cur = Some(ty);
        let mut guard = 0;
        while let Some(t) = cur {
            if t == of {
                return true;
            }
            cur = self.image.types[t.index()].parent;
            guard += 1;
            if guard > 1024 {
                break;
            }
        }
        false
    }

    /// The proc a call of the verb `verb` as a proc runs on a `ty` receiver: the nearest override, matched by the last segment of its
    /// path, since a verb with `set name = "Cancel Camera View"` keeps that display name while a subtype's `cancel_camera()` override
    /// keeps its own (host corpus `verb_override_set_name`; test decl_cleanup_destroy/tunnel).
    pub(crate) fn verb_override(&mut self, ty: TypeId, verb: ProcId) -> ProcId {
        if let Some(p) = self.verb_override_cache.get(&(ty, verb)) {
            return *p;
        }
        let tail = |vm: &Self, p: ProcId| -> Option<Vec<u8>> {
            let path = vm.image.string(vm.image.procs[p.index()].path?);
            Some(path.rsplit(|&c| c == b'/').next().unwrap_or(path).to_vec())
        };
        let want = tail(self, verb);
        let mut found = verb;
        'outer: for t in self.type_chain(ty) {
            let info = &self.image.types[t.index()];
            for q in info.verbs.iter().chain(info.procs.iter()) {
                if *q == verb {
                    break 'outer;
                }
                if want.is_some() && tail(self, *q) == want {
                    found = *q;
                    break 'outer;
                }
            }
        }
        self.verb_override_cache.insert((ty, verb), found);
        found
    }

    /// The proc named `name` visible on type `ty` (own procs first, then parents).
    pub fn find_proc(&mut self, ty: TypeId, name: StrId) -> Option<ProcId> {
        if let Some(c) = self.proc_cache.get(&(ty, name)) {
            return *c;
        }
        // The `.dmb` writes a proc's name with spaces for underscores, while a name
        // computed at run time (`call(x, "generated_reads")`, a `PROC_REF` text) keeps them: look for both spellings.
        let alt = self.alt_spelling(name);
        let mut found = None;
        'outer: for t in self.type_chain(ty) {
            for p in &self.image.types[t.index()].procs {
                let def = &self.image.procs[p.index()];
                if (def.name == Some(name) || (alt.is_some() && def.name == alt)) && !def.is_verb {
                    found = Some(*p);
                    break 'outer;
                }
            }
        }
        // A proc with `set name = "Psychic Whisper"` keeps that display name in the image; `call(M, "psychic_whisper")` names it by
        // its path (host corpus `call_by_name_set_name`). Looked for only when no display name matched.
        if found.is_none() {
            let want: Vec<u8> = self.image.string(name).iter().map(|&c| if c == b' ' { b'_' } else { c }).collect();
            'by_path: for t in self.type_chain(ty) {
                for p in &self.image.types[t.index()].procs {
                    let def = &self.image.procs[p.index()];
                    if def.is_verb {
                        continue;
                    }
                    let Some(path) = def.path else { continue };
                    let path = self.image.string(path);
                    let tail = path.rsplit(|&c| c == b'/').next().unwrap_or(path);
                    if tail == want.as_slice() {
                        found = Some(*p);
                        break 'by_path;
                    }
                }
            }
        }
        self.proc_cache.insert((ty, name), found);
        found
    }

    /// The proc `..()` from `proc` reaches: the next definition of the same name
    /// after it in its owner's own proc list (a type can list a proc twice: the
    /// generated override first, the declaration after), else the first one
    /// above the owner.
    pub(crate) fn parent_proc(&mut self, proc: ProcId) -> Option<ProcId> {
        let def = &self.image.procs[proc.index()];
        let ProcOwner::Type(owner) = def.owner else {
            return self.world_parent_proc(proc);
        };
        let name = def.name?;
        let is_verb = def.is_verb;
        let listed = &self.image.types[owner.index()].procs;
        if let Some(at) = listed.iter().position(|p| *p == proc) {
            for p in &listed[at + 1..] {
                let d = &self.image.procs[p.index()];
                if d.name == Some(name) && d.is_verb == is_verb {
                    return Some(*p);
                }
            }
        }
        let parent = self.image.types[owner.index()].parent?;
        if let Some(p) = self.find_proc(parent, name) {
            return Some(p);
        }
        // `..()` from an override of a verb reaches the verb (find_proc looks at procs only; host corpus `verb_override_set_name`).
        let tail = |vm: &Self, p: ProcId| -> Option<Vec<u8>> {
            let path = vm.image.string(vm.image.procs[p.index()].path?);
            Some(path.rsplit(|&c| c == b'/').next().unwrap_or(path).to_vec())
        };
        let want = tail(self, proc)?;
        for t in self.type_chain(parent) {
            let info = &self.image.types[t.index()];
            for q in info.verbs.iter().chain(info.procs.iter()) {
                if self.image.procs[q.index()].name == Some(name) || tail(self, *q).as_deref() == Some(want.as_slice()) {
                    return Some(*q);
                }
            }
        }
        None
    }

    /// `refcount(obj)`: the references to `obj` held by everything reachable from the roots (the globals, the running fiber's frames and
    /// stack, every live object's variables and its container) and the lists those reach. The argument itself is not counted.
    /// Limits: another fiber's frames are not roots (they are not visible from here), and every live object is a root.
    pub(crate) fn ref_count<H: Host>(&mut self, host: &mut H, fib: &Fiber, target: crate::ids::ObjId) -> usize {
        self.count_refs(host, fib, &Value::Obj(target))
    }

    pub(crate) fn list_ref_count<H: Host>(&mut self, host: &mut H, fib: &Fiber, target: crate::ids::ListId) -> usize {
        self.count_refs(host, fib, &Value::List(target))
    }

    fn count_refs<H: Host>(&mut self, host: &mut H, fib: &Fiber, target: &Value) -> usize {
        let key = |v: &Value| -> Option<(bool, u32)> {
            match v {
                Value::Obj(o) => Some((false, o.0)),
                Value::List(l) => Some((true, l.0)),
                _ => None,
            }
        };
        let Some(want) = key(target) else { return 0 };
        // The heap part: globals and every live object's values, and the lists they reach (each list once).
        let gen = host.heap_generation().map(|g| (g, self.globals_gen));
        let mut cached = matches!((&self.refcount_cache, gen), (Some(c), Some(g)) if c.gen == g);
        if cached {
            // Lists changed since: the heap part holds while none of them is one the heap reaches; the outer-frames part
            // likewise for its own lists. Those checked are dropped from the dirty set.
            let store = host.lists();
            match store.dirty() {
                None => cached = false,
                Some(d) => {
                    let heap = self.refcount_cache.as_ref().expect("checked above");
                    if d.iter().any(|l| heap.seen.contains(l)) {
                        cached = false;
                    } else {
                        if self.refcount_outer.as_ref().is_some_and(|o| d.iter().any(|l| o.seen.contains(l))) {
                            self.refcount_outer = None;
                        }
                        store.clear_dirty();
                    }
                }
            }
        }
        if cached {
            self.refcount_stats.0 += 1;
        } else {
            self.refcount_stats.1 += 1;
            let mut counts: crate::fxhash::FxHashMap<(bool, u32), u32> = Default::default();
            let mut seen: crate::fxhash::FxHashSet<u32> = Default::default();
            let mut pending: Vec<crate::ids::ListId> = Vec::new();
            let take = |v: &Value, counts: &mut crate::fxhash::FxHashMap<(bool, u32), u32>, pending: &mut Vec<crate::ids::ListId>, seen: &mut crate::fxhash::FxHashSet<u32>| {
                if let Some(k) = key(v) {
                    *counts.entry(k).or_insert(0) += 1;
                }
                if let Value::List(l) = v {
                    if seen.insert(l.0) {
                        pending.push(*l);
                    }
                }
            };
            for v in &self.globals {
                take(v, &mut counts, &mut pending, &mut seen);
            }
            let mut found: Vec<Value> = Vec::new();
            host.visit_object_values(&mut |_, v| {
                if matches!(v, Value::Obj(_) | Value::List(_)) {
                    found.push(v.clone());
                }
            });
            for v in &found {
                take(v, &mut counts, &mut pending, &mut seen);
            }
            drop(found);
            while let Some(l) = pending.pop() {
                let Some(list) = host.lists().get(l) else { continue };
                if list.vars_of.is_some() {
                    continue;
                }
                let items: Vec<Value> = list.items.iter().chain(list.assoc.iter().flatten()).cloned().collect();
                for v in &items {
                    take(v, &mut counts, &mut pending, &mut seen);
                }
            }
            let gen = host.heap_generation().map(|g| (g, self.globals_gen));
            host.lists().begin_tracking();
            self.refcount_outer = None;
            match gen {
                Some(gen) => self.refcount_cache = Some(RefCountCache { gen, counts, seen }),
                None => {
                    // No generation from the host: answer this call from the walk just made, cache nothing.
                    self.refcount_cache = None;
                    return self.count_frames(host, fib, want, &counts, &seen);
                }
            }
        }
        let cache = self.refcount_cache.take().expect("cache built or kept above");
        let n = self.count_frames(host, fib, want, &cache.counts, &cache.seen);
        self.refcount_cache = Some(cache);
        n
    }

    /// The heap part's count of `want` plus the references the running fiber's frames and stack hold, and the lists only they reach.
    /// The outer frames (all but the innermost [`REFCOUNT_INNER_FRAMES`]) cannot change while the inner ones run (a caller is
    /// parked), so their part is cached with the heap generation, the fiber and the outer frames' `(proc, pc)` as its key.
    fn count_frames<H: Host>(&mut self, host: &mut H, fib: &Fiber, want: (bool, u32), counts: &crate::fxhash::FxHashMap<(bool, u32), u32>, heap_seen: &crate::fxhash::FxHashSet<u32>) -> usize {
        let n = fib.frames.len();
        let k = n.saturating_sub(REFCOUNT_INNER_FRAMES);
        let outer_stack_end = if k < n { fib.frames[k].base.min(fib.stack.len()) } else { fib.stack.len() };
        let heap_gen = host.heap_generation().map(|g| (g, self.globals_gen));
        let key = heap_gen.filter(|_| fib.uid != 0 && k > 0).map(|g| OuterKey {
            gen: g,
            fiber: fib.uid,
            frames: fib.frames[..k].iter().map(|f| (f.proc.0, f.pc)).collect(),
            stack_end: outer_stack_end,
        });
        let outer_ok = matches!((&self.refcount_outer, &key), (Some(c), Some(k)) if c.key == *k);
        if !outer_ok {
            let mut part = OuterPart { key: key.clone().unwrap_or_default(), counts: Default::default(), seen: Default::default() };
            let mut pending: Vec<crate::ids::ListId> = Vec::new();
            let values: Vec<Value> = (0..k)
                .flat_map(|j| {
                    let f = &fib.frames[j];
                    fib.locals_of(j)
                        .iter()
                        .chain(fib.args_of(j).iter())
                        .chain([&f.src, &f.usr, &f.dot, &f.cache, &f.cache_key, &f.eval])
                        .cloned()
                        .chain(f.args_list().map(Value::List))
                })
                .chain(fib.stack[..outer_stack_end].iter().cloned())
                .collect();
            Self::refcount_walk(host, &values, &mut part.counts, &mut part.seen, heap_seen, None, &mut pending, &mut self.refcount_frame_values);
            if key.is_none() {
                // Nothing to key a cache on: use the part once.
                self.refcount_outer = None;
                let base = counts.get(&want).copied().unwrap_or(0) as usize + part.counts.get(&want).copied().unwrap_or(0) as usize;
                return base + self.count_inner(host, fib, k, outer_stack_end, want, heap_seen, &part.seen);
            }
            self.refcount_outer = Some(part);
        }
        let part = self.refcount_outer.take().expect("outer part built or kept above");
        let base = counts.get(&want).copied().unwrap_or(0) as usize + part.counts.get(&want).copied().unwrap_or(0) as usize;
        let inner = self.count_inner(host, fib, k, outer_stack_end, want, heap_seen, &part.seen);
        self.refcount_outer = Some(part);
        base + inner
    }

    /// References to `want` from the innermost frames `frames[k..]`, the stack above `stack_from`, and the lists only they reach.
    #[allow(clippy::too_many_arguments)]
    fn count_inner<H: Host>(&mut self, host: &mut H, fib: &Fiber, k: usize, stack_from: usize, want: (bool, u32), heap_seen: &crate::fxhash::FxHashSet<u32>, outer_seen: &crate::fxhash::FxHashSet<u32>) -> usize {
        let values: Vec<Value> = (k..fib.frames.len())
            .flat_map(|j| {
                let f = &fib.frames[j];
                fib.locals_of(j)
                    .iter()
                    .chain(fib.args_of(j).iter())
                    .chain([&f.src, &f.usr, &f.dot, &f.cache, &f.cache_key, &f.eval])
                    .cloned()
                    .chain(f.args_list().map(Value::List))
            })
            .chain(fib.stack[stack_from.min(fib.stack.len())..].iter().cloned())
            .collect();
        let mut counts = crate::fxhash::FxHashMap::default();
        let mut seen = crate::fxhash::FxHashSet::default();
        let mut pending = Vec::new();
        Self::refcount_walk(host, &values, &mut counts, &mut seen, heap_seen, Some(outer_seen), &mut pending, &mut self.refcount_frame_values);
        counts.get(&want).copied().unwrap_or(0) as usize
    }

    /// Count every object and list reference in `roots` and in the lists they reach that are in neither `skip` set (each list once).
    #[allow(clippy::too_many_arguments)]
    fn refcount_walk<H: Host>(
        host: &mut H,
        roots: &[Value],
        counts: &mut crate::fxhash::FxHashMap<(bool, u32), u32>,
        seen: &mut crate::fxhash::FxHashSet<u32>,
        skip: &crate::fxhash::FxHashSet<u32>,
        skip2: Option<&crate::fxhash::FxHashSet<u32>>,
        pending: &mut Vec<crate::ids::ListId>,
        visited: &mut u64,
    ) {
        let take = |v: &Value, counts: &mut crate::fxhash::FxHashMap<(bool, u32), u32>, seen: &mut crate::fxhash::FxHashSet<u32>, pending: &mut Vec<crate::ids::ListId>| {
            match v {
                Value::Obj(o) => *counts.entry((false, o.0)).or_insert(0) += 1,
                Value::List(l) => {
                    *counts.entry((true, l.0)).or_insert(0) += 1;
                    if !skip.contains(&l.0) && !skip2.is_some_and(|s| s.contains(&l.0)) && seen.insert(l.0) {
                        pending.push(*l);
                    }
                }
                _ => {}
            }
        };
        for v in roots {
            take(v, counts, seen, pending);
        }
        while let Some(l) = pending.pop() {
            let Some(list) = host.lists().get(l) else { continue };
            if list.vars_of.is_some() {
                continue;
            }
            let items: Vec<Value> = list.items.iter().chain(list.assoc.iter().flatten()).cloned().collect();
            *visited += items.len() as u64;
            for v in &items {
                take(v, counts, seen, pending);
            }
        }
    }

    fn world_def_path_ok(&self, p: ProcId) -> bool {
        self.image.procs[p.index()].path.is_some_and(|path| self.image.string(path).starts_with(b"/world/"))
    }

    /// Is `p` one of the `/world/` definitions of its name (the chain a world proc's `..()` walks)?
    pub(crate) fn is_world_chain(&self, p: ProcId) -> bool {
        self.world_def_path_ok(p) && self.image.world.global_procs.contains(&p)
    }

    /// The next, earlier-listed-last definition of the same `/world/` proc (the program lists the most derived first).
    fn world_parent_proc(&self, proc: ProcId) -> Option<ProcId> {
        if !self.world_def_path_ok(proc) {
            return None;
        }
        let name = self.image.procs[proc.index()].name?;
        let listed = &self.image.world.global_procs;
        let at = listed.iter().position(|p| *p == proc)?;
        listed[at + 1..].iter().copied().find(|p| self.world_def_path_ok(*p) && self.image.procs[p.index()].name == Some(name))
    }

    /// Start a fiber that calls `proc`.
    pub fn spawn_call<H: Host>(&mut self, host: &mut H, proc: ProcId, src: Value, usr: Value, args: Vec<Value>) -> Box<Fiber> {
        let mut fib = Box::new(Fiber { uid: fiber_uid(), ..Fiber::default() });
        self.push_frame(host, &mut fib, proc, src, usr, args, RetMode::Push);
        // It waits to start: its arguments, `src` and `usr` are counted until it runs ([`Vm::run`] unparks it).
        Self::park(host, &mut fib);
        fib
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_frame<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, proc: ProcId, src: Value, usr: Value, args: Vec<Value>, mode: RetMode) {
        let n = args.len();
        let mut args = args;
        fib.stack.extend(args.drain(..));
        self.recycle_vec(args);
        self.push_frame_stack(host, fib, proc, src, usr, n, mode);
    }

    /// Push a frame for `proc` whose `n` arguments are the top of the value stack: they move from there into the frame's slots
    /// (aot-10: a positional call takes no vector).
    #[allow(clippy::too_many_arguments)]
    /// The call trace, the census mark and the profile's call count for a frame being pushed (off the common path).
    #[cold]
    #[inline(never)]
    fn note_call(&mut self, fib: &Fiber, proc: ProcId, src: &Value, at: usize) {
        if self.census_at == Some(proc) && self.errors_at_census.is_none() {
            self.errors_at_census = Some(self.counters.errors.clone());
        }
        if let Some(pat) = self.call_trace.as_ref() {
            let d = &self.image.procs[proc.index()];
            let path = d.path.map(|p| String::from_utf8_lossy(self.image.string(p)).into_owned()).unwrap_or_default();
            if pat.split('|').any(|p| path.contains(p)) {
                // Paths of type values, ids of objects (`obj#id`, matched with `[bvm-err]` and the dumps), short texts and numbers.
                let show = |v: &Value| match v {
                    Value::Type { ty, .. } => String::from_utf8_lossy(self.image.string(self.image.types[ty.index()].path)).into_owned(),
                    Value::Obj(o) => format!("obj#{}", o.0),
                    Value::Str(t) => format!("{:?}", String::from_utf8_lossy(&t[..t.len().min(40)])),
                    Value::Num(n) => format!("{n}"),
                    other => other.kind_name().to_string(),
                };
                eprintln!("[bvm-call] {path} src {} args {:?}", show(src), fib.stack[at..].iter().map(show).collect::<Vec<_>>());
            }
        }
        if self.profile {
            *self.counters.proc_calls.entry(proc.0).or_insert(0) += 1;
        }
    }

    pub(crate) fn push_frame_stack<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, proc: ProcId, src: Value, usr: Value, n: usize, mode: RetMode) {
        let at = fib.stack.len() - n;
        if self.census_at.is_some() || self.call_trace.is_some() || self.profile {
            self.note_call(fib, proc, &src, at);
        }
        let i = proc.index();
        if self.proc_defaults.len() <= i || self.proc_defaults[i].is_none() {
            self.build_proc_defaults(proc);
        }
        let Some(d) = &self.proc_defaults[i] else { unreachable!("built above") };
        let nparams = d.params.len();
        let slots = fib.slots.len();
        fib.slots.extend_from_slice(&d.locals);
        let nlocals = d.locals.len();
        // The arguments move from the value stack to the slots bitwise (a `drain` cost 13 ns a value, aot-10).
        fib.slots.reserve(n);
        // SAFETY: `at + n` is the stack's length and the slots have room for `n` more; the values are moved (the stack's
        // length drops below them, so they are not dropped twice).
        unsafe {
            let len = fib.slots.len();
            std::ptr::copy_nonoverlapping(fib.stack.as_ptr().add(at), fib.slots.as_mut_ptr().add(len), n);
            fib.stack.set_len(at);
            fib.slots.set_len(len + n);
        }
        if n < nparams {
            fib.slots.extend_from_slice(&d.params[n..]);
        }
        let nargs = n.max(nparams);
        #[cfg(feature = "infer-check")]
        for (i, a) in fib.slots[slots + nlocals..].iter().take(nparams).enumerate() {
            crate::infercheck::note(host, crate::infercheck::Place::Arg(proc, i as u32), a);
        }
        // The frame's places (arguments, `src`, `usr`) are not counted while the fiber runs (`lifetime.rs`); a fiber that waits
        // to start is parked ([`Vm::spawn_call`]).
        let pushed_at = {
            let rc = &mut host.lists().rc;
            rc.clock += 1;
            rc.clock
        };
        fib.frames.push(Frame {
            proc,
            pc: 0,
            slots: slots as u32,
            nlocals: nlocals as u32,
            nargs: nargs as u32,
            passed: n as u32,
            flag: false,
            cache: src.clone(),
            src,
            usr,
            dot: Value::Null,
            cache_key: Value::Null,
            eval: Value::Null,
            base: fib.stack.len(),
            mode,
            pushed_at,
            cold: None,
        });
    }

    #[cold]
    fn build_proc_defaults(&mut self, proc: ProcId) {
        let image = self.image.clone();
        let def = &image.procs[proc.index()];
        let locals: Box<[Value]> = def.locals.iter().map(|l| self.const_value(&l.default)).collect();
        let params: Box<[Value]> = def.params.iter().map(|p| self.const_value(&p.default)).collect();
        let i = proc.index();
        if self.proc_defaults.len() <= i {
            self.proc_defaults.resize_with(i + 1, || None);
        }
        self.proc_defaults[i] = Some(ProcDefaults { locals, params });
    }

    /// An empty vector for a frame's locals or a call's arguments, from the pool when it has one.
    #[inline]
    pub(crate) fn take_vec(&mut self) -> Vec<Value> {
        self.vec_pool.pop().unwrap_or_default()
    }

    /// Give a frame's vector back to the pool (its values are dropped now).
    #[inline]
    pub(crate) fn recycle_vec(&mut self, mut v: Vec<Value>) {
        if v.capacity() != 0 && v.capacity() <= POOL_VEC_MAX && self.vec_pool.len() < POOL_MAX {
            v.clear();
            self.vec_pool.push(v);
        }
    }

    /// Give a frame's cold part back: what it held is dropped now, its vectors' room is kept for the next frame that needs one.
    #[inline]
    pub(crate) fn recycle_cold(&mut self, mut c: Box<Cold>) {
        if self.cold_pool.len() < POOL_MAX {
            c.args_list = None;
            c.cache_saved.clear();
            c.key_saved.clear();
            c.iter = None;
            c.iter_saved.clear();
            c.tries.clear();
            self.cold_pool.push(c);
        }
    }

    /// Pop a call's `n` arguments into a pooled vector (bottom first).
    #[inline]
    pub(crate) fn pop_args_pooled(&mut self, fib: &mut Fiber, n: usize) -> Result<Vec<Value>, Trap> {
        let base = fib.frames.last().map(|f| f.base).unwrap_or(0);
        if fib.stack.len() < base + n {
            return Err(Trap::Runtime("value stack underflow".into()));
        }
        let mut v = self.take_vec();
        let at = fib.stack.len() - n;
        v.extend(fib.stack.drain(at..));
        Ok(v)
    }

    /// The sampled per-proc self time (`BVM_PROFILE=1`), most first, estimated ms (one instruction in 64 is timed).
    pub fn print_proc_profile(&self, title: &str, n: usize) {
        let mut v: Vec<(u32, u64)> = self.counters.proc_nanos.iter().map(|(p, ns)| (*p, *ns * 64)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        eprintln!("{title} (sampled, estimated ms):");
        for (p, ns) in v.iter().take(n) {
            eprintln!("    {:>8} ms {}", ns / 1_000_000, self.proc_label(ProcId(*p)));
        }
    }

    /// The iteration category bit of a value: mob 1, obj 2, turf 32, area 256; 0 for anything else (a datum, a number, text).
    /// A movable that is neither a mob nor an obj (a screen object is `/atom/movable/screen`) passes the obj bit, as DreamDaemon's
    /// typed loops admit it (host corpus `for_typed_plain_movable`; the pAI HUD and radial ring loops).
    fn category_of<H: Host>(host: &H, roots: &[Option<TypeId>; 5], image: &ProgramImage, v: &Value) -> u32 {
        let Value::Obj(o) = v else { return 0 };
        let Some(mut t) = host.type_of(*o) else { return 0 };
        loop {
            for (i, bit) in [1u32, 2, 32, 256, 2].iter().enumerate() {
                if roots[i] == Some(t) {
                    return *bit;
                }
            }
            match image.types[t.index()].parent {
                Some(p) => t = p,
                None => return 0,
            }
        }
    }

    /// A reference to an object `del()` deleted reads as null (DreamDaemon nulls every reference when it deletes).
    #[inline(always)]
    pub(crate) fn live<H: Host>(host: &H, v: Value) -> Value {
        match v {
            Value::Obj(o) if host.is_deleted(o) => Value::Null,
            v => v,
        }
    }

    /// Whether the instruction at `pc` of `proc` (debug lines skipped) pops the value below it as a call's argument list: the arglist
    /// call forms, `new` and `image()` with named arguments, `animate()`, `filter()`, and a call whose argument count is 0xffff.
    fn next_pops_arglist(&self, proc: ProcId, pc: usize) -> bool {
        let code = &self.image.procs[proc.index()].code;
        // PopCache (0x143) sits between the package and the call of `A?.f(x, name = v)` (host corpus `named_args_null_conditional`).
        let Some(next) = code[pc.min(code.len())..].iter().find(|i| !matches!(i.opcode, 0x84 | 0x85 | 0x143)) else { return false };
        match next.opcode {
            0xc9 | 0xca | 0xcb | 0xcc | 0xcd | 0xcf | 0xd3 | 0x117 | 0x128 | 0x13b | 0x17b => true,
            0x29 | 0x2a => word(next, 1) == 0xffff,
            _ => false,
        }
    }

    /// `path/name` of a proc, for traces.
    pub fn proc_label(&self, p: ProcId) -> String {
        let def = &self.image.procs[p.index()];
        let path = def.path.map(|x| String::from_utf8_lossy(self.image.string(x)).into_owned()).unwrap_or_default();
        let name = def.name.map(|x| String::from_utf8_lossy(self.image.string(x)).into_owned()).unwrap_or_default();
        format!("{path}/{name}")
    }

    /// Run `fib` until it finishes, sleeps, or has spent `budget`. The budget is charged once per frame entry (a call, a
    /// return, any instruction `exec` runs) and once per loop back-edge, not per instruction: it bounds a runaway loop and
    /// sets how often a long fiber yields, and those are the only places where either can happen.
    ///
    /// The slice runs on a native stack of its own from the pool (`stack.rs`, aot-9). A native body that sleeps or spends the
    /// budget suspends that stack (`aot::suspend`): it stays with the fiber ([`Fiber::native`]) and the next `run` resumes it
    /// where it stopped, so the fiber must not move meanwhile (it is kept boxed; checked here).
    #[cfg(windows)]
    pub fn run<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, budget: u64) -> Result<Outcome, VmError> {
        let guard = self.aot.enter_stack();
        let suspender = self.aot.suspender;
        self.aot.wake_budget = budget;
        let mut ns = match fib.native.take() {
            Some(ns) => {
                assert!(std::ptr::eq(ns.at, fib), "a fiber moved while its native stack was suspended");
                ns
            }
            None => {
                let out: std::rc::Rc<std::cell::RefCell<Option<Result<Outcome, VmError>>>> = Default::default();
                let put = out.clone();
                let (vm, h, f): (*mut Vm, *mut H, *mut Fiber) = (self, host, fib);
                let job = move |s: &crate::stack::Suspend| {
                    // SAFETY: the Vm, the host and the (boxed) fiber outlive the stack's run: each `run` that resumes it is
                    // handed the same objects (the fiber's address is checked above), and a cancelled stack touches none
                    // of them (`aot::suspend`).
                    unsafe {
                        (*vm).aot.suspender = s as *const crate::stack::Suspend as usize;
                        let r = (*vm).run_here(&mut *h, &mut *f, budget);
                        *put.borrow_mut() = Some(r);
                    }
                };
                let job: Box<dyn FnOnce(&crate::stack::Suspend) + '_> = Box::new(job);
                // SAFETY: see above; the lifetime is erased only to hand the job to the stack.
                let job: Box<dyn FnOnce(&crate::stack::Suspend) + 'static> = unsafe { std::mem::transmute(job) };
                NativeStack { co: crate::stack::Coroutine::new(job), out, at: fib }
            }
        };
        let state = ns.co.resume();
        self.aot.suspender = suspender;
        self.aot.leave_stack(guard);
        match state {
            crate::stack::State::Done => ns.out.borrow_mut().take().expect("the slice ran on its stack"),
            crate::stack::State::Suspended => {
                let why = self.aot.pending.take().expect("a native stack suspended without saying why");
                fib.native = Some(ns);
                Ok(why)
            }
        }
    }

    #[cfg(not(windows))]
    pub fn run<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, budget: u64) -> Result<Outcome, VmError> {
        self.run_here(host, fib, budget)
    }

    fn run_here<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, budget: u64) -> Result<Outcome, VmError> {
        match self.wake_fiber(host, fib) {
            Woken::Run(_) => {}
            Woken::Sleep(d) => return Ok(Outcome::Sleep(d)),
            Woken::Done(v) => return Ok(Outcome::Done(v)),
        }
        let mut left = budget;
        let out = if self.profile { self.run_loop::<true, H>(host, fib, &mut left, 0) } else { self.run_loop::<false, H>(host, fib, &mut left, 0) };
        let out = out.map(|e| match e {
            Exit::Out(o) => o,
            Exit::Below(_) => unreachable!("a run with no floor ended below it"),
        });
        // A cancelled native stack (the fiber is being dropped) touches nothing more.
        if crate::stack::cancelling() {
            return out;
        }
        self.pause_fiber(host, fib, &out);
        out
    }

    /// What a fiber does when it runs again (a slice starts, or a suspended native body wakes): a host answer it waits for, its
    /// places uncounted, a deleted `src` ending its frames. `Run(stopped)`: go on (`stopped`: frames at the top ended).
    pub(crate) fn wake_fiber<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Woken {
        host.lists().rc.collecting = host.collects();
        // A fiber parked on a host answer (a prompt) sleeps on until the answer comes.
        let answer = match fib.waiting {
            Some(t) => match host.park_answer(t) {
                Some(v) => Some(v),
                None => return Woken::Sleep(PARK_POLL_TICKS),
            },
            None => None,
        };
        let mut stopped = false;
        if fib.parked {
            Self::unpark(host, fib);
            // A proc whose `src` was deleted while it slept does not wake (host corpus `lt_del_stops_procs`).
            if fib.frames.last().is_some_and(|f| matches!(f.src, Value::Obj(o) if host.is_deleted(o))) {
                stopped = true;
                if let Ok(Step::Done(v)) = self.stop_deleted_frames(host, fib) {
                    return Woken::Done(v);
                }
            }
        }
        if let Some(v) = answer {
            fib.waiting = None;
            if let Some(top) = fib.stack.last_mut() {
                *top = v;
            }
        }
        // The kept list describes the fiber that ran last: another one's entries are looked at again.
        self.requeue_kept(host, fib);
        Woken::Run(stopped)
    }

    /// What a fiber does before it stops, sleeps or yields: a pass when the table has anything (its result is held by the
    /// caller), and a sleeping fiber's places counted.
    pub(crate) fn pause_fiber<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, out: &Result<Outcome, VmError>) {
        let done = matches!(out, Ok(Outcome::Done(_)) | Err(_));
        if self.nest == 0 && (!host.lists().rc.zero.is_empty() || (done && !self.rc_kept_list.is_empty())) {
            let result = match out {
                Ok(Outcome::Done(v)) => v.clone(),
                _ => Value::Null,
            };
            self.reclaim(host, fib, std::slice::from_ref(&result));
        }
        if matches!(out, Ok(Outcome::Sleep(_) | Outcome::Yield)) {
            Self::park(host, fib);
        }
    }

    /// The interpreter loop. `PROFILE` (`BVM_PROFILE=1`) counts every instruction by opcode and times one in 64; the plain
    /// loop does neither.
    ///
    /// `floor`: the loop ends when the fiber has fewer frames (`Exit::Below`), as [`crate::aot::run_interp`] runs one frame
    /// on a native body's stack; 0 runs the fiber to its end.
    pub(crate) fn run_loop<const PROFILE: bool, H: Host>(&mut self, host: &mut H, fib: &mut Fiber, left: &mut u64, floor: usize) -> Result<Exit, VmError> {
        let image = self.image.clone();
        // The running proc's decoded code (`fastcode.rs`), refreshed when a call or return changes the proc. The last few procs'
        // code stays at hand (`recent`): a call and its return switch between two procs, and a swap moves the `Arc` without
        // touching its count.
        let mut cur_proc: Option<ProcId> = None;
        let mut cur_fast: Arc<[crate::fastcode::Fast]> = Arc::from(Vec::new());
        let mut recent: [(Option<ProcId>, Option<Arc<[crate::fastcode::Fast]>>); 4] = Default::default();
        // The last frame segment's mode and depth (generated bodies installed: `AotState::transitions`).
        let mut seg: Option<(bool, usize)> = None;
        'frame: loop {
            let Some(frame) = fib.frames.last() else {
                return Ok(Exit::Out(Outcome::Done(Value::Null)));
            };
            if fib.frames.len() < floor {
                return Ok(Exit::Below(false));
            }
            if *left == 0 {
                return Ok(Exit::Out(Outcome::Yield));
            }
            *left -= 1;
            if DUMP_REQUEST.load(std::sync::atomic::Ordering::Relaxed) {
                self.stall_dump(fib);
            }
            let proc = frame.proc;
            if cur_proc != Some(proc) {
                let next = match recent.iter_mut().find(|(p, _)| *p == Some(proc)) {
                    Some(slot) => {
                        slot.0 = None;
                        slot.1.take()
                    }
                    None => None,
                };
                let next = next.unwrap_or_else(|| self.fast_code(proc));
                let prev = std::mem::replace(&mut cur_fast, next);
                // The previous proc takes the first free slot, else the oldest (slot 0), the rest moving down.
                let slot = match recent.iter().position(|(p, _)| p.is_none()) {
                    Some(i) => i,
                    None => {
                        recent.rotate_left(1);
                        recent.len() - 1
                    }
                };
                recent[slot] = (cur_proc, Some(prev));
                cur_proc = Some(proc);
            }
            let code = &image.procs[proc.index()].code;
            // A generated body (`aot.rs`): it runs the frame until it calls, returns, traps, sleeps or spends the budget, then
            // the loop goes on as after an interpreted instruction. Off under `BVM_PROFILE` (the profile counts instructions).
            if !PROFILE {
                let body = host.aot_body(self, proc);
                if self.aot.counting {
                    let depth = fib.frames.len();
                    self.aot.note_transition(seg, (body.is_some(), depth));
                    // An interpreted proc calling a body: count the caller (`AotState::crossings`).
                    if body.is_some() && matches!(seg, Some((false, d)) if depth > d) && depth >= 2 {
                        crate::aot::bump(&mut self.aot.crossings, fib.frames[depth - 2].proc.0);
                    }
                    seg = Some((body.is_some(), depth));
                }
                if let Some(body) = body {
                    self.aot.entered += 1;
                    let mut at = Vm::frame(fib).pc;
                    match body(self, host, fib, code, &cur_fast, &mut at, left) {
                        crate::fastcode::Flow::Out(Ok(Step::Next)) | crate::fastcode::Flow::Same | crate::fastcode::Flow::Back => continue 'frame,
                        crate::fastcode::Flow::Out(r) => {
                            // The frame that raised it: a body runs its generated callees directly (`aot::call_direct`), so
                            // that is the frame on top, not always `proc`.
                            let raised = fib.frames.last().map_or(proc, |f| f.proc);
                            let trapped = r.is_err();
                            if let Some(out) = self.settle(host, fib, &image, raised, at, r)? {
                                return Ok(Exit::Out(out));
                            }
                            if trapped && fib.frames.len() < floor {
                                return Ok(Exit::Below(true));
                            }
                            continue 'frame;
                        }
                    }
                }
            }
            loop {
                if self.nest == 0 && host.lists().rc.due {
                    self.reclaim(host, fib, &[]);
                    if fib.frames.last().map(|f| f.proc) != Some(proc) {
                        continue 'frame;
                    }
                }
                let pc = Vm::frame(fib).pc;
                let (fop, insn) = match (cur_fast.get(pc), code.get(pc)) {
                    (Some(f), Some(i)) => (*f, i),
                    _ => {
                        let r = self.do_return(host, fib, None);
                        if let Some(out) = self.settle(host, fib, &image, proc, pc, r)? {
                            return Ok(Exit::Out(out));
                        }
                        continue 'frame;
                    }
                };
                Vm::frame(fib).pc = pc + 1;
                let flow = if PROFILE { self.step_profiled(host, fib, insn, fop, proc) } else { self.step(host, fib, insn, fop) };
                match flow {
                    crate::fastcode::Flow::Same => {}
                    crate::fastcode::Flow::Back => {
                        if *left == 0 {
                            return Ok(Exit::Out(Outcome::Yield));
                        }
                        *left -= 1;
                        if DUMP_REQUEST.load(std::sync::atomic::Ordering::Relaxed) {
                            self.stall_dump(fib);
                        }
                    }
                    crate::fastcode::Flow::Out(Ok(Step::Next)) => continue 'frame,
                    crate::fastcode::Flow::Out(r) => {
                        let trapped = r.is_err();
                        if let Some(out) = self.settle(host, fib, &image, proc, pc, r)? {
                            return Ok(Exit::Out(out));
                        }
                        // A trap settled below the floor (a `try` further down caught it, or the frame was aborted): the
                        // native caller goes on from the frame's pc, not with a returned value.
                        if trapped && fib.frames.len() < floor {
                            return Ok(Exit::Below(true));
                        }
                        continue 'frame;
                    }
                }
            }
        }
    }

    /// One instruction under `BVM_PROFILE`: counted by opcode, one in 64 timed (by opcode, by proc, by variable kind).
    #[inline(never)]
    fn step_profiled<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, fop: crate::fastcode::Fast, proc: ProcId) -> crate::fastcode::Flow {
        if matches!(fop, crate::fastcode::Fast::Nop) {
            return crate::fastcode::Flow::Same;
        }
        let op = insn.opcode as usize;
        if op >= self.counters.executed.len() {
            self.counters.executed.resize(op + 1, 0);
        }
        self.counters.executed[op] += 1;
        *self.counters.proc_ops.entry((proc.0, crate::aot::fast_tag(&fop), op as u16)).or_insert(0) += 1;
        let allocs = (ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed), LISTS_MADE.load(std::sync::atomic::Ordering::Relaxed));
        let sampled = self.counters.executed[op] % 64 == 0;
        if self.stackprof.is_some() {
            return self.step_stacks(host, fib, insn, fop, proc, op, allocs, sampled);
        }
        if !sampled {
            let r = self.step(host, fib, insn, fop);
            self.note_op_allocs(op, allocs);
            return r;
        }
        let t = std::time::Instant::now();
        let r = self.step(host, fib, insn, fop);
        self.note_op_allocs(op, allocs);
        self.note_sampled(insn, op, proc, t.elapsed().as_nanos() as u64);
        r
    }

    /// [`Vm::step_profiled`] with call stacks on (`stackprof.rs`): a generic instruction notes the fiber's procs first (it may
    /// start a nested call), a host-class opcode is timed on every run, and a timed instruction is charged, less the nested calls
    /// it made, to its stack.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn step_stacks<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, fop: crate::fastcode::Fast, proc: ProcId, op: usize, allocs: (u64, u64), sampled: bool) -> crate::fastcode::Flow {
        let generic = matches!(fop, crate::fastcode::Fast::Generic);
        let host_op = generic && crate::ops::lookup(op as u32).is_some_and(|r| r.class == crate::ops::Class::Host);
        let nests = crate::stackprof::may_nest(fop);
        if generic {
            if let Some(sp) = self.stackprof.as_mut() {
                *sp.generic_runs.entry(op as u32).or_insert(0) += 1;
            }
        }
        if nests {
            self.sp_push_outer(host, fib);
        }
        if !sampled && !host_op {
            let r = self.step(host, fib, insn, fop);
            self.note_op_allocs(op, allocs);
            if nests {
                self.sp_pop_outer();
            }
            return r;
        }
        let nested0 = self.stackprof.as_ref().map_or(0, |s| s.nested_ns);
        let t = std::time::Instant::now();
        let r = self.step(host, fib, insn, fop);
        let all = t.elapsed().as_nanos() as u64;
        self.note_op_allocs(op, allocs);
        if nests {
            self.sp_pop_outer();
        }
        let nested = self.stackprof.as_ref().map_or(0, |s| s.nested_ns) - nested0;
        let own = all.saturating_sub(nested);
        if host_op {
            if let Some(sp) = self.stackprof.as_mut() {
                sp.note_host(op, own, all);
            }
        }
        if sampled {
            self.note_sampled(insn, op, proc, all);
            let leaf = if generic { crate::stackprof::LEAF } else { crate::stackprof::LEAF_FAST } | op as u32;
            self.sp_sample(host, fib, leaf, own);
        }
        r
    }

    /// The per-opcode, per-proc and per-variable-kind accounting of one timed instruction (`ns`: its elapsed time).
    fn note_sampled(&mut self, insn: &Insn, op: usize, proc: ProcId, ns: u64) {
        if op >= self.counters.op_nanos.len() {
            self.counters.op_nanos.resize(op + 1, (0, 0));
        }
        let e = &mut self.counters.op_nanos[op];
        e.0 += ns;
        e.1 += 1;
        *self.counters.proc_nanos.entry(proc.index() as u32).or_insert(0) += ns;
        if op == 0x33 || op == 0x34 {
            if let Some(Operand::Var(v)) = insn.operands.first() {
                let e = self.counters.var_nanos.entry((if op == 0x33 { "GetVar" } else { "SetVar" }, var_kind(v))).or_insert((0, 0));
                e.0 += ns;
                e.1 += 1;
                if op == 0x34 {
                    if let rustydream_image::VarRef::SetCache(_, b) = v {
                        if let rustydream_image::VarRef::Field(f) = b.as_ref() {
                            let e = self.counters.field_write_nanos.entry(*f).or_insert((0, 0));
                            e.0 += ns;
                            e.1 += 1;
                        }
                    }
                }
            }
        }
    }

    #[inline]
    fn note_op_allocs(&mut self, op: usize, before: (u64, u64)) {
        let n = ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed).wrapping_sub(before.0);
        if n != 0 {
            if op >= self.counters.op_allocs.len() {
                self.counters.op_allocs.resize(op + 1, 0);
            }
            self.counters.op_allocs[op] += n;
        }
        let l = LISTS_MADE.load(std::sync::atomic::Ordering::Relaxed).wrapping_sub(before.1);
        if l != 0 {
            if op >= self.counters.op_lists.len() {
                self.counters.op_lists.resize(op + 1, 0);
            }
            self.counters.op_lists[op] += l;
        }
    }

    /// The stall watch's request ([`DUMP_REQUEST`]): print the running fiber's stack, answered at a frame entry or a loop
    /// back-edge.
    #[cold]
    #[inline(never)]
    pub(crate) fn stall_dump(&mut self, fib: &Fiber) {
        DUMP_REQUEST.store(false, std::sync::atomic::Ordering::Relaxed);
        let frames: Vec<String> = fib.backtrace().iter().rev().take(24).map(|(p, pc)| format!("{} pc {pc}", self.proc_label(*p))).collect();
        eprintln!(
            "[bvm-stall] running fiber ({} frames, innermost first, {} detached waiting; refcount() so far: {} from the heap cache, {} heap walks, {} values in frame-only lists):",
            fib.frames.len(),
            self.detached.len(),
            self.refcount_stats.0,
            self.refcount_stats.1,
            self.refcount_frame_values
        );
        for f in frames {
            eprintln!("[bvm-stall]     {f}");
        }
        if self.profile {
            self.print_proc_profile("[bvm-stall] proc self time so far", 15);
        }
    }

    /// What an instruction's result means for the fiber, other than carrying on (`Ok(Step::Next)` returns `None` at once):
    /// a sleep (here or detached for `set waitfor = FALSE`), the end, or a runtime error, thrown value or unimplemented opcode
    /// raised by the instruction at `pc` of `proc`.
    #[inline(never)]
    pub(crate) fn settle<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, image: &Arc<ProgramImage>, proc: ProcId, pc: usize, result: Result<Step, Trap>) -> Result<Option<Outcome>, VmError> {
            match result {
            Ok(Step::Next) => {}
            Ok(Step::Sleep(d)) => {
                // `set waitfor = FALSE`: the proc's caller carries on at once with null while the proc (and what it called) sleeps on.
                let detach = fib.frames.iter().rposition(|f| image.procs[f.proc.index()].flags_compact & 4 == 0);
                match detach {
                    Some(k) if k > 0 => {
                        let mut tail = fib.frames.split_off(k);
                        let base = tail[0].base;
                        let stack = fib.stack.split_off(base);
                        let first = tail[0].slots;
                        let slots = fib.slots.split_off(first as usize);
                        for f in tail.iter_mut() {
                            f.base -= base;
                            f.slots -= first;
                        }
                        match std::mem::replace(&mut tail[0].mode, RetMode::Discard) {
                            RetMode::Push => fib.stack.push(Value::Null),
                            RetMode::Discard => {}
                            RetMode::PushValue(v) => fib.stack.push(v),
                        }
                        let mut sleeper = Box::new(Fiber { frames: tail, slots, stack, uid: fiber_uid(), waiting: fib.waiting.take(), ..Fiber::default() });
                        Self::park(host, &mut sleeper);
                        fib.spawned.push((d.max(0.0), sleeper));
                    }
                    _ => return Ok(Some(Outcome::Sleep(d))),
                }
            }
            Ok(Step::Done(v)) => return Ok(Some(Outcome::Done(v))),
            Err(Trap::Unimplemented(op)) => {
                *self.counters.unimplemented.entry(op).or_insert(0) += 1;
                let name = ops::lookup(op).map(|r| r.name).unwrap_or("?");
                return Err(self.fatal(fib, proc, pc, format!("opcode {op:#x} ({name}) is not implemented"), Some(op)));
            }
            Err(Trap::Runtime(msg)) => {
                if std::env::var_os("BVM_ERR_TRACE").is_some() {
                    let def = &image.procs[proc.index()];
                    let path = def.path.map(|p| String::from_utf8_lossy(image.string(p)).into_owned()).unwrap_or_default();
                    let name = def.name.map(|p| String::from_utf8_lossy(image.string(p)).into_owned()).unwrap_or_default();
                    eprintln!("[bvm-err] {msg} in {path}/{name} pc {pc} (opcode {:#x})", insn_op(&image.procs[proc.index()].code, pc));
                    // The frame's values: src, args and locals by name, objects with their type (which instance failed).
                    if let Some(f) = fib.frames.last() {
                        let show = |v: &Value| match v {
                            Value::Obj(o) => match host.type_of(*o) {
                                Some(t) => format!("{}#{}", String::from_utf8_lossy(image.string(image.types[t.index()].path)), o.0),
                                None => format!("obj#{}", o.0),
                            },
                            Value::Str(t) => format!("{:?}", String::from_utf8_lossy(&t[..t.len().min(60)])),
                            Value::Num(n) => format!("{n}"),
                            other => other.kind_name().to_string(),
                        };
                        let named = |n: StrId| String::from_utf8_lossy(image.string(n)).into_owned();
                        let mut line = format!("  src {}", show(&f.src));
                        let k = fib.frames.len() - 1;
                        for (i, a) in fib.args_of(k).iter().enumerate() {
                            line.push_str(&format!(" | {}={}", def.params.get(i).map_or(String::new(), |p| named(p.name)), show(a)));
                        }
                        for (i, l) in fib.locals_of(k).iter().enumerate() {
                            line.push_str(&format!(" | {}={}", def.locals.get(i).map_or(String::new(), |p| named(p.name)), show(l)));
                        }
                        eprintln!("[bvm-err]{line}");
                    }
                    // A recursion limit: the stack that reached it, innermost first (which procs call each other).
                    if msg.starts_with("Maximum recursion") {
                        for f in fib.frames.iter().rev().take(60) {
                            let d = &image.procs[f.proc.index()];
                            let path = d.path.map(|p| String::from_utf8_lossy(image.string(p)).into_owned()).unwrap_or_default();
                            eprintln!("[bvm-err]   at {path} pc {}", f.pc);
                        }
                    }
                }
                let caller = fib.frames.len().checked_sub(2).and_then(|i| fib.frames.get(i)).map_or(u32::MAX, |f| f.proc.index() as u32);
                *self.counters.errors.entry((proc.index() as u32, pc, caller, msg.clone())).or_insert(0) += 1;
                if fib.frames.iter().any(Frame::has_tries) {
                    *self.errors_caught.entry((proc.index() as u32, pc, caller, msg.clone())).or_insert(0) += 1;
                    let v = host.runtime_exception(&msg);
                    let _ = self.unwind(host, fib, v);
                } else {
                    self.abort_proc(host, fib, &msg)?;
                }
            }
            Err(Trap::Throw(v)) => {
                if fib.frames.iter().any(Frame::has_tries) {
                    let _ = self.unwind(host, fib, v);
                } else {
                    // DreamDaemon logs a thrown non-exception with an empty message.
                    self.abort_proc(host, fib, "")?;
                }
            }
            // Settled already (a native body's trap, a stopped callee): the frame on top goes on.
            Err(Trap::Resume(_)) => {}
            // The fiber is being dropped with its native stack suspended: unwind without touching the Vm or the host.
            Err(Trap::Cancel) => return Err(VmError { message: "cancelled".into(), proc: Some(proc), pc, unimplemented: None }),
            Err(Trap::Fatal(e)) => {
                fib.frames.clear();
                fib.slots.clear();
                fib.stack.clear();
                return Err(*e);
            }
        }
        Ok(None)
    }

    /// No `try` anywhere in the fiber: DreamDaemon logs the error and ends only the proc that
    /// raised it; its caller continues with null (checked against 516.1687).
    fn abort_proc<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, msg: &str) -> Result<(), VmError> {
        host.report_error(msg);
        match self.do_return(host, fib, Some(Value::Null)) {
            Ok(Step::Done(_)) => {
                self.release_all_frames(host, fib);
                Ok(())
            }
            Ok(_) => Ok(()),
            Err(_) => Err(VmError { message: msg.to_string(), proc: None, pc: 0, unimplemented: None }),
        }
    }

    fn fatal(&mut self, fib: &mut Fiber, proc: ProcId, pc: usize, message: String, unimplemented: Option<u32>) -> VmError {
        fib.frames.clear();
        fib.slots.clear();
        fib.stack.clear();
        VmError { message, proc: Some(proc), pc, unimplemented }
    }

    /// Unwind to the nearest `try`; `Err(value)` if there is none.
    fn unwind<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, value: Value) -> Result<(), Value> {
        while let Some(frame) = fib.frames.last_mut() {
            if let Some(t) = frame.cold.as_mut().and_then(|c| c.tries.pop()) {
                frame.pc = t.handler;
                fib.stack.truncate(t.stack_len);
                fib.stack.push(value);
                return Ok(());
            }
            let base = frame.base;
            if let Some(mut f) = fib.frames.pop() {
                let top = fib.frames.len();
                self.release_frame_places(host, &mut f, &fib.slots, top);
                fib.slots.truncate(f.slots as usize);
            }
            fib.stack.truncate(base);
        }
        Err(value)
    }

    pub(crate) fn do_return<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, value: Option<Value>) -> Result<Step, Trap> {
        let gives = match self.end_frame(host, fib, value) {
            Ended::Done(v) => return Ok(Step::Done(v)),
            Ended::Gives(v) => v,
        };
        if let Some(v) = gives {
            fib.stack.push(v);
        }
        // A caller whose `src` was deleted meanwhile stops too (DreamDaemon: host corpus `lt_del_stops_procs`).
        if fib.frames.last().is_some_and(|f| matches!(f.src, Value::Obj(o) if host.is_deleted(o))) {
            return self.stop_deleted_frames(host, fib);
        }
        Ok(Step::Next)
    }

    /// The top frame returns `value` (`None`: its `.`): its places, slots and stack part go. What its caller receives under the
    /// frame's [`RetMode`] comes back, not pushed ([`Vm::do_return`] pushes it; a native body keeps it in hand, `aot::ret`).
    pub(crate) fn end_frame<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, value: Option<Value>) -> Ended {
        // The frame is released where it is and dropped in place (a 224-byte move out of the stack cost as much as the
        // release, aot-10).
        let top = fib.frames.len().checked_sub(1).expect("return with no frame");
        let frame = &mut fib.frames[top];
        let value = match value {
            Some(v) => v,
            // `.` stops holding the value: it is the call's result now, a temporary of the caller.
            None => std::mem::replace(&mut frame.dot, Value::Null),
        };
        infer_note!(host, crate::infercheck::Place::Ret(frame.proc), &value);
        self.release_frame_places(host, frame, &fib.slots, top);
        let frame = &mut fib.frames[top];
        fib.slots.truncate(frame.slots as usize);
        // The value given back leaves the frame's places too (`.` or a `return x` of a local): when nothing counts it, the next
        // instruction's pass sees it on the caller's stack (or gone, for a discarded call).
        if matches!(value, Value::Obj(_) | Value::List(_)) {
            self.let_go(host, &value, top);
        }
        // BVM_CALL_TRACE also prints what a traced proc returns (`[bvm-ret]`), matched to its `[bvm-call]` line by path and src.
        if let Some(pat) = self.call_trace.as_ref() {
            let d = &self.image.procs[frame.proc.index()];
            let path = d.path.map(|p| String::from_utf8_lossy(self.image.string(p)).into_owned()).unwrap_or_default();
            if pat.split('|').any(|p| path.contains(p)) {
                let show = |v: &Value| match v {
                    Value::Obj(o) => format!("obj#{}", o.0),
                    Value::Str(t) => format!("{:?}", String::from_utf8_lossy(&t[..t.len().min(40)])),
                    Value::Num(n) => format!("{n}"),
                    other => other.kind_name().to_string(),
                };
                eprintln!("[bvm-ret] {path} src {} -> {}", show(&frame.src), show(&value));
            }
        }
        let (base, mode, cold) = (frame.base, std::mem::replace(&mut frame.mode, RetMode::Discard), frame.cold.take());
        fib.frames.truncate(top);
        fib.stack.truncate(base);
        if let Some(c) = cold {
            self.recycle_cold(c);
        }
        let frame_mode = mode;
        // The frame's stack part and registers went: a pass is due if the last one kept something for them.
        self.statement_boundary(host, fib);
        if fib.frames.is_empty() {
            return Ended::Done(value);
        }
        Ended::Gives(match frame_mode {
            RetMode::Push => Some(value),
            RetMode::Discard => None,
            RetMode::PushValue(v) => Some(v),
        })
    }

    /// The frames at the top of `fib` whose `src` was deleted end, each giving null to its caller, as DreamDaemon stops every
    /// proc running on an object `del()` deletes (host corpus `lt_del_stops_procs`). A caller further down with a deleted `src`
    /// stops when control comes back to it ([`Vm::do_return`]).
    pub(crate) fn stop_deleted_frames<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Result<Step, Trap> {
        while fib.frames.last().is_some_and(|f| matches!(f.src, Value::Obj(o) if host.is_deleted(o))) {
            let mut frame = fib.frames.pop().expect("checked above");
            let top = fib.frames.len();
            self.release_frame_places(host, &mut frame, &fib.slots, top);
            fib.slots.truncate(frame.slots as usize);
            fib.stack.truncate(frame.base);
            let Frame { mode, cold, .. } = frame;
            if let Some(c) = cold {
                self.recycle_cold(c);
            }
            if fib.frames.is_empty() {
                return Ok(Step::Done(Value::Null));
            }
            match mode {
                RetMode::Push => fib.stack.push(Value::Null),
                RetMode::Discard => {}
                RetMode::PushValue(v) => fib.stack.push(v),
            }
        }
        Ok(Step::Next)
    }

    #[inline(always)]
    pub(crate) fn pop(fib: &mut Fiber) -> Result<Value, Trap> {
        let base = fib.frames.last().map(|f| f.base).unwrap_or(0);
        if fib.stack.len() <= base {
            return Err(Trap::Runtime("value stack underflow".into()));
        }
        Ok(fib.stack.pop().unwrap())
    }

    #[inline(always)]
    pub(crate) fn peek(fib: &Fiber) -> Result<Value, Trap> {
        let base = fib.frames.last().map(|f| f.base).unwrap_or(0);
        if fib.stack.len() <= base {
            return Err(Trap::Runtime("value stack underflow".into()));
        }
        Ok(fib.stack.last().unwrap().clone())
    }

    /// The top of the value stack, borrowed (above the frame's base), as [`Vm::peek`] checks it.
    #[inline(always)]
    pub(crate) fn peek_ref(fib: &Fiber) -> Result<&Value, Trap> {
        let base = fib.frames.last().map(|f| f.base).unwrap_or(0);
        if fib.stack.len() <= base {
            return Err(Trap::Runtime("value stack underflow".into()));
        }
        Ok(&fib.stack[fib.stack.len() - 1])
    }

    pub(crate) fn popn(fib: &mut Fiber, n: usize) -> Result<Vec<Value>, Trap> {
        let base = fib.frames.last().map(|f| f.base).unwrap_or(0);
        if fib.stack.len() < base + n {
            return Err(Trap::Runtime("value stack underflow".into()));
        }
        let at = fib.stack.len() - n;
        Ok(fib.stack.split_off(at))
    }

    #[inline(always)]
    pub(crate) fn frame(fib: &mut Fiber) -> &mut Frame {
        fib.frames.last_mut().expect("no frame")
    }

    pub(crate) fn count_of(c: Count, insn: &Insn) -> usize {
        let w = |i: u8| word(insn, i as usize) as usize;
        match c {
            Count::N(n) => n as usize,
            Count::Op(i) => w(i),
            Count::OpPlus(i, k) => w(i) + k as usize,
            Count::Twice(i) => 2 * w(i),
            Count::CallArgs(i) => {
                let n = w(i);
                if n == 0xffff {
                    1
                } else {
                    n
                }
            }
            Count::Special => 0,
        }
    }

    pub(crate) fn exec<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn) -> Result<Step, Trap> {
        let op = insn.opcode;
        macro_rules! pop {
            () => {
                Self::pop(fib)?
            };
        }
        macro_rules! push {
            ($v:expr) => {{
                let v = $v;
                fib.stack.push(v)
            }};
        }
        macro_rules! jump {
            ($t:expr) => {{
                let t = $t;
                Self::frame(fib).pc = t;
            }};
        }
        match op {
            // ---- control flow
            0x00 => return self.do_return(host, fib, None),
            0x12 => {
                let v = pop!();
                return self.do_return(host, fib, Some(v));
            }
            0x0f | 0xf8 => jump!(target(insn, 0)),
            0x10 | 0xf9 => {
                if Self::frame(fib).flag {
                    jump!(target(insn, 0))
                }
            }
            0x11 | 0xfa => {
                if !Self::frame(fib).flag {
                    jump!(target(insn, 0))
                }
            }
            0xb2 => {
                // JmpOr: a truthy top jumps keeping it, else it is dropped.
                if Self::peek(fib)?.truthy() {
                    jump!(target(insn, 0))
                } else {
                    fib.stack.pop();
                }
            }
            0xb3 => {
                if !Self::peek(fib)?.truthy() {
                    jump!(target(insn, 0))
                } else {
                    fib.stack.pop();
                }
            }
            0x84 => {}
            0x85 => self.statement_boundary(host, fib),
            0x78 => {
                let subject = pop!();
                let Some(Operand::Switch { cases, default }) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad switch operand".into()));
                };
                let mut to = *default as usize;
                for (v, t) in cases {
                    let cv = self.img_value(v);
                    if cv.dm_eq(&subject) {
                        to = *t as usize;
                        break;
                    }
                }
                jump!(to)
            }
            0x7a => {
                let subject = pop!();
                let Some(Operand::RangeSwitch { ranges, exact, default }) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad switch operand".into()));
                };
                let mut to = *default as usize;
                let mut hit = false;
                if let Value::Num(n) = &subject {
                    for (lo, hi, t) in ranges {
                        let (l, h) = (self.img_value(lo), self.img_value(hi));
                        if let (Some(l), Some(h)) = (l.as_num(), h.as_num()) {
                            if *n >= l && *n <= h {
                                to = *t as usize;
                                hit = true;
                                break;
                            }
                        }
                    }
                }
                if !hit {
                    for (v, t) in exact {
                        let cv = self.img_value(v);
                        if cv.dm_eq(&subject) {
                            to = *t as usize;
                            break;
                        }
                    }
                }
                jump!(to)
            }
            0x79 => {
                let Some(Operand::PickSwitch { cases, default }) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad pick operand".into()));
                };
                let r = self.rand_u32() & 0xffff;
                let mut to = *default as usize;
                for (threshold, t) in cases {
                    if r < *threshold {
                        to = *t as usize;
                        break;
                    }
                }
                jump!(to)
            }
            0xb1 => {
                let Some(Operand::PickProb(targets)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad PickProb operand".into()));
                };
                let weights = Self::popn(fib, targets.len())?;
                let w: Vec<f32> = weights.iter().map(|v| v.as_num().unwrap_or(0.0)).collect();
                let total: f32 = w.iter().sum();
                if total == 0.0 {
                    return Err(Trap::Runtime("At least one element must have non-zero probability".into()));
                }
                // A negative total picks the first element (DreamDaemon 516.1687, `op_pickprob_neg`).
                let mut to = if total < 0.0 { targets[0] as usize } else { targets.last().copied().unwrap_or(0) as usize };
                if total > 0.0 {
                    let r = self.rand_unit() * total;
                    let mut acc = 0.0;
                    for (i, x) in w.iter().enumerate() {
                        acc += x;
                        if r < acc {
                            to = targets[i] as usize;
                            break;
                        }
                    }
                }
                jump!(to)
            }
            0x24 => {
                let d = pop!();
                return Ok(Step::Sleep(d.as_num().unwrap_or(0.0)));
            }
            0x25 => {
                let d = pop!();
                let delay = d.as_num().unwrap_or(0.0);
                let after = target(insn, 0);
                let mut child_frame = Self::frame(fib).clone();
                let slots = fib.slots[child_frame.slots as usize..].to_vec();
                child_frame.base = 0;
                child_frame.slots = 0;
                child_frame.mode = RetMode::Discard;
                if let Some(c) = child_frame.cold.as_mut() {
                    c.tries.clear();
                    c.iter = None;
                    c.iter_saved.clear();
                }
                // The copy holds what the frame holds (spawn copies the locals): it waits parked, which counts its places.
                let mut child = Box::new(Fiber { frames: vec![child_frame], slots, uid: fiber_uid(), ..Fiber::default() });
                Self::park(host, &mut child);
                Self::frame(fib).pc = after;
                fib.spawned.push((delay, child));
            }
            0x12c => {
                let stack_len = fib.stack.len();
                let handler = target(insn, 0);
                let f = Self::frame(fib);
                let start = f.pc;
                f.cold(&mut self.cold_pool).tries.push(TryFrame { start, handler, stack_len });
            }
            0x12e => {
                let f = Self::frame(fib);
                if let Some(c) = f.cold.as_mut() {
                    c.tries.pop();
                }
                f.pc = target(insn, 0);
            }
            0x12f => {
                let to = target(insn, 0);
                let f = Self::frame(fib);
                if let Some(c) = f.cold.as_mut() {
                    while let Some(t) = c.tries.last() {
                        if to >= t.start && to < t.handler {
                            break;
                        }
                        c.tries.pop();
                    }
                }
                f.pc = to;
            }
            0x12d => {
                let v = pop!();
                return Err(Trap::Throw(v));
            }
            0xc7 => {
                let v = pop!();
                let text = self.to_text(host, &v);
                return Err(Trap::Runtime(String::from_utf8_lossy(&text).into_owned()));
            }

            // ---- stack and variables
            0x50 => push!(Value::Num(word(insn, 0) as u16 as f32)),
            0x60 => {
                let Some(Operand::Value(v)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad PushVal operand".into()));
                };
                let val = self.img_value(v);
                push!(val)
            }
            0x51 => {
                // A discarded value (`new /x` alone, a call's unused result) may have been the last reference.
                let v = pop!();
                if matches!(v, Value::Obj(_) | Value::List(_)) {
                    let frame = fib.frames.len().saturating_sub(1);
                    self.let_go(host, &v, frame);
                }
            }
            0xfb => {
                let n = word(insn, 0) as usize;
                Self::popn(fib, n)?;
            }
            0x13c => {
                let v = Self::peek(fib)?;
                push!(v)
            }
            0x33 => {
                let Some(Operand::Var(var)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad GetVar operand".into()));
                };
                let v = self.read_var(host, fib, var)?;
                push!(v)
            }
            0x34 => {
                let Some(Operand::Var(var)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad SetVar operand".into()));
                };
                let v = pop!();
                self.write_var(host, fib, var, v)?;
            }
            0x35 => {
                let Some(Operand::Var(var)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad SetVarExpr operand".into()));
                };
                let v = Self::peek(fib)?;
                self.write_var(host, fib, var, v)?;
            }
            0x36 => {
                let f = Self::frame(fib).flag;
                push!(Value::bool(f))
            }
            0x0d => {
                let v = pop!();
                Self::frame(fib).flag = v.truthy();
            }
            0x0e => {
                let v = pop!();
                push!(Value::bool(!v.truthy()))
            }
            0x13f => {
                let v = Self::frame(fib).eval.clone();
                push!(v)
            }
            0x142 => self.push_cache(fib),
            0x143 => self.pop_cache(host, fib)?,
            0x15b => {
                let f = Self::frame(fib);
                let c = f.cache_key.clone();
                f.cold(&mut self.cold_pool).key_saved.push(c);
            }
            0x15c => {
                let v = Self::frame(fib).cold.as_mut().and_then(|c| c.key_saved.pop()).ok_or_else(|| Trap::Runtime("cache key save stack underflow".into()))?;
                self.set_cache_key(host, fib, v);
            }
            0x13d | 0x13e => {
                let v = pop!();
                if self.set_cache_null(host, fib, v, op == 0x13d) {
                    jump!(target(insn, 0));
                }
            }

            // ---- increments and augmented assignment
            0x62..=0x67 => {
                let Some(Operand::Var(var)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad increment operand".into()));
                };
                let place = self.place(host, fib, var)?;
                let old = self.read_place(host, fib, &place)?;
                if let Value::Obj(_) = old {
                    let name: &[u8] = if matches!(op, 0x62 | 0x63 | 0x66) { b"operator++" } else { b"operator--" };
                    if let Some(r) = self.user_proc(host, &old, name, vec![])? {
                        self.write_place(host, fib, &place, r.clone())?;
                        match op {
                            0x62 | 0x64 => push!(r),
                            0x63 | 0x65 => push!(old.clone()),
                            _ => {}
                        }
                        return Ok(Step::Next);
                    }
                }
                let n = match &old {
                    Value::Null | Value::Str(_) => 0.0,
                    Value::Num(n) => *n,
                    other => {
                        return Err(Trap::Runtime(format!("Cannot increment {}", other.kind_name())));
                    }
                };
                let delta = if matches!(op, 0x62 | 0x63 | 0x66) { 1.0 } else { -1.0 };
                let new = Value::Num(n + delta);
                self.write_place(host, fib, &place, new.clone())?;
                match op {
                    0x62 | 0x64 => push!(new),
                    0x63 | 0x65 => push!(Value::Num(n)),
                    _ => {}
                }
            }
            0x45..=0x4e | 0x177 => {
                let Some(Operand::Var(var)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad augmented-assignment operand".into()));
                };
                let rhs = pop!();
                let place = self.place(host, fib, var)?;
                let old = self.read_place(host, fib, &place)?;
                let new = self.augment(host, op, old, rhs)?;
                self.write_place(host, fib, &place, new.clone())?;
                Self::frame(fib).eval = new;
            }

            // ---- comparison and arithmetic
            0x37 | 0x71 => {
                let b = pop!();
                let a = Self::peek(fib)?;
                let eq = self.equal(host, &a, &b)?;
                Self::frame(fib).flag = eq;
            }
            0x38 => {
                let b = pop!();
                let a = pop!();
                let eq = self.equal(host, &a, &b)?;
                push!(Value::bool(!eq))
            }
            0x140 | 0x141 => {
                let b = pop!();
                let a = pop!();
                let eq = match (&a, &b) {
                    // Element-wise, and each item's associated value too (null when it has none); a nested list is compared
                    // by identity (host corpus `list_equiv_assoc`).
                    (Value::List(x), Value::List(y)) => {
                        // Compared in place: no copy of either side (a copy of both lists per `~=` was most of the
                        // shared-cache guard's boot time).
                        let lists = host.lists();
                        match (lists.get(*x), lists.get(*y)) {
                            (Some(xl), Some(yl)) => {
                                fn val(l: &crate::list::DmList, i: usize) -> Option<&Value> {
                                    l.assoc.as_ref().and_then(|a| a.get(i))
                                }
                                xl.items.len() == yl.items.len()
                                    && xl.items.iter().zip(&yl.items).all(|(p, q)| p.dm_equiv(q))
                                    && (0..xl.items.len()).all(|i| match (val(xl, i), val(yl, i)) {
                                        (None, None) => true,
                                        (p, q) => p.unwrap_or(&Value::Null).dm_equiv(q.unwrap_or(&Value::Null)),
                                    })
                            }
                            _ => false,
                        }
                    }
                    (Value::Obj(x), Value::Obj(y)) if x != y => host.objects_equivalent(*x, *y).unwrap_or(false),
                    _ => a.dm_equiv(&b),
                };
                push!(Value::bool(eq == (op == 0x140)))
            }
            0x39..=0x3c => {
                let b = pop!();
                let a = pop!();
                let r = self.compare(host, op, &a, &b)?;
                push!(Value::bool(r))
            }
            0x3d => {
                let v = pop!();
                match v {
                    Value::Obj(_) => {
                        let r = host.operator(op, &v, &Value::Null).map_err(Trap::Runtime)?;
                        push!(r)
                    }
                    other => match other.as_num() {
                        Some(n) => push!(Value::Num(-n)),
                        None => push!(Value::Num(0.0)),
                    },
                }
            }
            0x3e | 0x3f | 0x40 | 0x41 | 0x42 | 0x6a | 0x7e | 0x7f | 0x80 | 0x82 | 0x83 | 0x176 => {
                let b = pop!();
                let a = pop!();
                let r = self.binary(host, op, a, b)?;
                push!(r)
            }
            0x81 => {
                let v = pop!();
                if let Some(r) = self.user_proc(host, &v, b"operator~", vec![])? {
                    push!(r);
                } else {
                    let n = v.as_num().ok_or_else(|| Trap::Runtime("Cannot apply ~ to this value".into()))?;
                    push!(Value::Num((!(n as i64) & 0xff_ffff) as f32))
                }
            }

            // ---- lists
            0x1a => {
                let n = word(insn, 0) as usize;
                let items = Self::popn(fib, n)?;
                let id = host.lists().alloc_items(items);
                push!(Value::List(id))
            }
            // `var/L[n]` and `var/global/L[n]`: pops the size, pushes a list of that many nulls (host corpus `census_sized_list`;
            // the walls' `damage_overlays[16]` read `[1]` out of bounds when the size was ignored).
            0x19 => {
                let n = match Self::popn(fib, 1)?.pop() {
                    Some(Value::Num(n)) if n > 0.0 => n as usize,
                    _ => 0,
                };
                let id = host.lists().alloc_items(vec![Value::Null; n]);
                push!(Value::List(id))
            }
            0xc8 | 0x17c => {
                let n = word(insn, 0) as usize;
                let flat = Self::popn(fib, 2 * n)?;
                let mut l = crate::list::DmList::default();
                l.alist = insn.opcode == 0x17c;
                // Positional elements arrive as (index, value) pairs. A call's named-argument package (the next instruction pops it as an
                // arglist) keeps them as number keys, which tell a positional argument from a named one whose value is null; a list()
                // holds them as plain elements (`list("a" = 1, "b")` holds "a" and "b": host corpus `census_mixed_list_literal`).
                let package = !l.alist && self.next_pops_arglist(Self::frame(fib).proc, Self::frame(fib).pc);
                for pair in flat.chunks(2) {
                    // A named argument whose name a positional text argument of the same call spells takes that argument's place
                    // (DreamDaemon builds the package as a list, so `f("b", b = 2)` is `list("b" = 2)`: a = null, b = 2); a positional
                    // argument after it is then an error (host corpus `named_arg_spelled_positionally`; xform `sets_off("blast", blast = ...)`).
                    if package {
                        if let Value::Str(name) = &pair[0] {
                            let spelled = l.items.iter().zip(l.assoc.iter().flatten()).position(|(k, v)| {
                                matches!(k, Value::Num(_)) && matches!(v, Value::Str(t) if t[..] == name[..])
                            });
                            if let Some(i) = spelled {
                                if l.items[i + 1..].iter().any(|k| matches!(k, Value::Num(_))) {
                                    return Err(Trap::Runtime("positional parameters must precede all named args".into()));
                                }
                                l.remove_at(i);
                            }
                        }
                    }
                    // A repeated key overwrites (checked against DreamDaemon 516.1687).
                    match &pair[0] {
                        Value::Num(_) if !l.alist && !package => l.push(pair[1].clone()),
                        Value::Num(_) | Value::Null => l.push_assoc(pair[0].clone(), pair[1].clone()),
                        key => l.assoc_set(key.clone(), pair[1].clone()),
                    }
                }
                let id = host.lists().alloc(l);
                push!(Value::List(id))
            }
            0x7b => {
                let key = pop!();
                let list = pop!();
                let v = self.index_value(host, &list, &key)?;
                push!(v)
            }
            0x7c => {
                let key = pop!();
                let list = pop!();
                let v = pop!();
                self.set_index_value(host, &list, &key, v)?;
            }
            0xa9 => {
                let mode = word(insn, 0);
                let res = if mode == 11 {
                    let item = pop!();
                    let hi = pop!();
                    let lo = pop!();
                    match (item.as_num(), lo.as_num(), hi.as_num()) {
                        (Some(x), Some(l), Some(h)) => x >= l && x <= h,
                        _ => false,
                    }
                } else {
                    let item = pop!();
                    let container = pop!();
                    match &container {
                        Value::List(l) => {
                            host.lists().get(*l).map(|l| l.position(&item).is_some()).unwrap_or(false)
                                || (matches!(item, Value::Obj(_)) && host.in_without_element(&container, &item))
                        }
                        Value::Null => false,
                        // `x in 5`, `x in "abc"`: false, no error (ntnet relay's `src in L ? 1 : 0` parses as `src in (L ? 1 : 0)`;
                        // host corpus `in_non_list`).
                        Value::Num(_) | Value::Str(_) => false,
                        // `x in initial(T.list_var)`: the built default initial() gives is no list; false, no error (unit_test_boot_skips;
                        // host corpus `in_initial_built_default`).
                        Value::Hidden(_) => false,
                        Value::GlobalVars => match &item {
                            Value::Str(name) => self.find_str(name).is_some_and(|id| self.global_names.contains_key(&id)),
                            _ => false,
                        },
                        other => {
                            let items = host.contents(other).map_err(Trap::Runtime)?;
                            items.iter().any(|i| i.dm_eq(&item)) || (matches!(item, Value::Obj(_)) && host.in_without_element(other, &item))
                        }
                    }
                };
                Self::frame(fib).flag = res;
            }

            // ---- iteration
            0x52 => {
                let kind = word(insn, 0);
                // Kinds that iterate a built-in's result without making the list first: `block(A, B)` (6), `view` (7),
                // `oview` (8), `range` (13), `orange` (14), `viewers` (15), `oviewers` (16), `hearers` (17), `ohearers` (18)
                // with their two arguments, and `block(x1, y1, z1, x2, y2, z2)` (19) with six (read off the game's
                // disassembly: `for(var/turf/T in RANGE_TURFS(r, centre))` is kind 19). The host computes the list.
                let builtin = match kind {
                    6 => Some((2usize, 0x1f_u32)),
                    7 => Some((2, 0x1b)),
                    8 => Some((2, 0x1c)),
                    13 => Some((2, 0x59)),
                    14 => Some((2, 0xad)),
                    15 => Some((2, 0xe5)),
                    16 => Some((2, 0xe6)),
                    17 => Some((2, 0xe7)),
                    18 => Some((2, 0xe8)),
                    19 => Some((6, 0x1f)),
                    _ => None,
                };
                let container = match builtin {
                    Some((n, op)) => {
                        let mut args = Self::popn(fib, n)?;
                        // `hearers(src, null)`: BYOND takes the two arguments in either order; the host's built-ins read
                        // [dist, center].
                        if n == 2 && matches!(args[0], Value::Obj(_)) && !matches!(args[1], Value::Obj(_)) && op != 0x1f {
                            args.swap(0, 1);
                        }
                        self.host_usr = fib.frames.last().and_then(|f| match f.usr {
                            Value::Obj(o) => Some(o),
                            _ => None,
                        });
                        let r = host.builtin_vm(self, op, &args, &[]).map_err(Trap::Runtime);
                        self.host_usr = None;
                        r?
                    }
                    None => pop!(),
                };
                let mask = word(insn, 1);
                let mut state = IterState { items: Vec::new(), pos: 0, pairs: None, last: Value::Null, mask: mask & ITER_CATEGORIES };
                match &container {
                    Value::List(l) => {
                        let list = host.lists().get(*l).ok_or_else(|| Trap::Runtime("bad list".into()))?;
                        state.items = list.items.clone();
                        if kind == 20 {
                            state.pairs = Some(*l);
                        }
                    }
                    Value::Null => {}
                    Value::GlobalVars => state.items = self.global_var_names(),
                    other => state.items = host.contents_for_loop(other, state.mask).map_err(Trap::Runtime)?,
                }
                // The loop holds its snapshot of the items (and the list a key/value loop reads) until it ends.
                Self::count_iter(host, &state);
                let old = Self::frame(fib).cold(&mut self.cold_pool).iter.replace(state);
                Self::drop_iter(host, old);
            }
            0x53 => {
                let roots = self.category_roots;
                let next = loop {
                    let f = Self::frame(fib);
                    let (v, mask) = match f.iter() {
                        Some(it) if it.pos < it.items.len() => {
                            let v = it.items[it.pos].clone();
                            it.pos += 1;
                            (v, it.mask)
                        }
                        _ => break None,
                    };
                    if mask != 0 && Self::category_of(host, &roots, &self.image, &v) & mask == 0 {
                        continue;
                    }
                    if let Some(it) = Self::frame(fib).iter() {
                        it.last = v.clone();
                    }
                    break Some(v);
                };
                let next = next.map(|v| Self::live(host, v));
                let f = Self::frame(fib);
                match next {
                    Some(v) => {
                        f.flag = true;
                        push!(v)
                    }
                    None => {
                        // The finished loop's snapshot stays (and holds its items) until the next loop of the frame replaces it
                        // or the frame ends, as on DreamDaemon (`lt_atom_loc`: an item moved out during the loop goes when the
                        // next loop starts).
                        f.flag = false;
                        push!(Value::Null)
                    }
                }
            }
            0x54 => {
                let c = Self::frame(fib).cold(&mut self.cold_pool);
                let cur = c.iter.take();
                c.iter_saved.push(cur);
            }
            0x55 => {
                let c = Self::frame(fib).cold(&mut self.cold_pool);
                let restored = c.iter_saved.pop().unwrap_or(None);
                let old = std::mem::replace(&mut c.iter, restored);
                Self::drop_iter(host, old);
            }
            0x17e => {
                let Some(Operand::Var(var)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad IterPairValue operand".into()));
                };
                let (pairs, last) = {
                    match Self::frame(fib).iter() {
                        Some(it) => (it.pairs, it.last.clone()),
                        None => (None, Value::Null),
                    }
                };
                let v = match pairs {
                    Some(l) => host.lists().get(l).map(|x| x.assoc_get(&last)).unwrap_or(Value::Null),
                    None => Value::Null,
                };
                self.write_var(host, fib, var, v)?;
            }
            0xfc | 0xfe => {
                let n = if op == 0xfc { 2 } else { 3 };
                let len = fib.stack.len();
                if len < n {
                    return Err(Trap::Runtime("stack underflow".into()));
                }
                for v in &fib.stack[len - n..] {
                    if v.as_num().is_none() {
                        return Err(Trap::Runtime("Invalid range in for loop".into()));
                    }
                }
            }
            0xfd | 0xff => {
                let Some(Operand::Var(var)) = insn.operands.get(1) else {
                    return Err(Trap::Runtime("bad ForRange operand".into()));
                };
                let n = if op == 0xfd { 2 } else { 3 };
                let len = fib.stack.len();
                if len < n {
                    return Err(Trap::Runtime("stack underflow".into()));
                }
                let cur = fib.stack[len - n].as_num().unwrap_or(0.0);
                let end = fib.stack[len - n + 1].as_num().unwrap_or(0.0);
                let step = if n == 3 { fib.stack[len - 1].as_num().unwrap_or(1.0) } else { 1.0 };
                let go = if step >= 0.0 { cur <= end } else { cur >= end };
                if go {
                    fib.stack[len - n] = Value::Num(cur + step);
                    self.write_var(host, fib, var, Value::Num(cur))?;
                } else {
                    jump!(target(insn, 0))
                }
            }

            // ---- calls and construction
            0x29 | 0x2a | 0x2b | 0xcb | 0x2c | 0x2d | 0xc9 | 0x2e | 0x2f | 0xca | 0x30 | 0xcd | 0xb5 | 0xcc | 0x01 | 0xcf => {
                return self.exec_call(host, fib, insn);
            }
            0x0c => {
                let v = pop!();
                match v {
                    Value::Obj(o) => {
                        // `del(x)` runs the type's own Del(): its `..()` deletes; one that does not call it leaves the object
                        // (host corpus `lt_del_no_parent`). A type with no Del() is deleted at once.
                        self.del_object(host, o).map_err(Trap::Runtime)?;
                        if fib.frames.last().is_some_and(|f| matches!(f.src, Value::Obj(s) if host.is_deleted(s))) {
                            return self.stop_deleted_frames(host, fib);
                        }
                    }
                    Value::List(l) => host.lists().free(l),
                    _ => {}
                }
            }

            // ---- text and formatting
            0x02 => {
                let Some(Operand::Str(tpl)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad Format operand".into()));
                };
                let n = word(insn, 1) as usize;
                let args = self.pop_args_pooled(fib, n)?;
                let template = self.str_value(*tpl);
                // Formatted into a buffer the interpreter keeps, then copied once into the text value.
                let mut out = std::mem::take(&mut self.text_buf);
                out.clear();
                self.format_into(host, &template, &args, &mut out);
                self.recycle_vec(args);
                let v = Value::bytes(&out);
                self.text_buf = out;
                push!(v)
            }
            0x03 => {
                let value = pop!();
                let target = pop!();
                if self.user_proc(host, &target, b"operator<<", vec![value.clone()])?.is_none() {
                    let text = strip_style_markers(self.to_text(host, &value));
                    host.output(&target, &value, &text).map_err(Trap::Runtime)?;
                }
            }
            0x04 => {
                let Some(Operand::Str(tpl)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad OutputFormat operand".into()));
                };
                let n = word(insn, 1) as usize;
                let args = Self::popn(fib, n)?;
                let target = pop!();
                let template = self.str_value(*tpl);
                let out = strip_style_markers(self.format(host, &template, &args));
                let value = Value::bytes(&out);
                host.output(&target, &value, &out).map_err(Trap::Runtime)?;
            }
            0x6c => {
                let n = word(insn, 0) as usize;
                let vals = Self::popn(fib, n)?;
                let mut out = Vec::new();
                for v in &vals {
                    out.extend_from_slice(&self.to_text(host, v));
                }
                push!(Value::bytes(&out))
            }

            _ => return self.exec_simple(host, fib, insn),
        }
        Ok(Step::Next)
    }
}

/// Raw text-macro markers (`0xff, m`) left in a string constant; style markers print nothing.
pub(crate) fn strip_style_markers(t: Vec<u8>) -> Vec<u8> {
    if !t.contains(&0xff) {
        return t;
    }
    let mut out = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        if t[i] == 0xff && i + 1 < t.len() && (0x15..=0x29).contains(&t[i + 1]) {
            i += 2;
        } else {
            out.push(t[i]);
            i += 1;
        }
    }
    out
}

fn insn_op(code: &[Insn], pc: usize) -> u32 {
    code.get(pc).map_or(0, |i| i.opcode)
}

/// A variable operand's kind, for the GetVar/SetVar profile split: `x.field` reads are `cache.field` after the SetCache.
fn var_kind(v: &rustydream_image::VarRef) -> &'static str {
    use rustydream_image::VarRef;
    match v {
        VarRef::Local(_) => "local",
        VarRef::Arg(_) => "arg",
        VarRef::Global(_) => "global",
        VarRef::Field(_) => "field",
        VarRef::Src | VarRef::Usr | VarRef::Dot | VarRef::World | VarRef::Null => "src/usr/./world",
        VarRef::SetCache(a, b) => match (a.as_ref(), b.as_ref()) {
            (VarRef::Src, VarRef::Field(_)) => "src.field",
            (_, VarRef::Field(_)) => "x.field",
            (_, VarRef::CacheIndex) => "x[i]",
            _ => "chain",
        },
        VarRef::CacheIndex => "cache[i]",
        _ => "other",
    }
}
