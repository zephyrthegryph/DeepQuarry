//! Stage 5: the boot sequence, run through the interpreter.
//!
//! Order (what DreamDaemon does): global and static initializers, then the
//! compiled map, then `world/New()`, then whatever `world/New()` started keeps
//! running on the world clock. `sleep` and `spawn` come back from the
//! interpreter as data; this scheduler runs them in world ticks (a tick is
//! `tick_lag`; time jumps to the next wake-up, nothing waits in real time).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rustydream_bvm::ops;
use rustydream_bvm::{Fiber, ObjId, Outcome, Value, Vm, VmError};
use rustydream_image::ProcId;

use crate::map::MapReport;
use crate::world::{WORLD_OBJ, World};

/// Real milliseconds (since [`epoch`]) the running slice began; 0 between slices. The boot's guard thread reads it.
pub static SLICE_STARTED_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The process's reference instant for [`SLICE_STARTED_MS`].
pub fn epoch() -> Instant {
    static E: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *E.get_or_init(Instant::now)
}

/// CPU seconds the calling thread has run (user + kernel; Windows `GetThreadTimes`, elsewhere 0): the echoed `world.log` lines carry
/// it (`cpu=`) so a boot phase can be timed in CPU as well as wall time on a loaded machine (`runtime/tools/pair_boot.sh`).
pub fn thread_cpu_secs() -> f64 {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut std::ffi::c_void;
            fn GetThreadTimes(h: *mut std::ffi::c_void, c: *mut u64, e: *mut u64, k: *mut u64, u: *mut u64) -> i32;
        }
        let (mut c, mut e, mut k, mut u) = (0u64, 0u64, 0u64, 0u64);
        // SAFETY: the pseudo-handle of the current thread and four out-parameters of FILETIME size.
        let ok = unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) };
        if ok != 0 {
            return (k + u) as f64 / 1e7;
        }
    }
    0.0
}

/// Instructions one fiber runs before it is put back in the queue.
const SLICE: u64 = 5_000_000;

/// A failure that ended a fiber.
#[derive(Clone, Debug)]
pub struct Failure {
    pub when_tick: f32,
    pub proc: Option<ProcId>,
    pub proc_label: String,
    pub pc: usize,
    pub message: String,
    pub unimplemented_opcode: Option<u32>,
}

pub struct Runner {
    pub vm: Vm,
    pub world: World,
    queue: BTreeMap<(u32, u64), (Box<Fiber>, bool)>,
    seq: u64,
    /// Time in ticks (`world.time`).
    pub now: f32,
    pub failures: Vec<Failure>,
    pub fibers_run: u64,
    /// Queue keys (`seq`) of the fibers suspended in the middle of their code, and the peaks ([`Self::suspended_peak`]).
    suspended: std::collections::HashSet<u64>,
    suspended_peak: usize,
    suspended_depth_peak: usize,
    pub slices: u64,
    /// The main fiber's end: `Some(true)` returned, `Some(false)` failed.
    pub main_done: Option<bool>,
    /// `BWORLD_SAMPLE=<seconds>`: print what the running fiber is doing that often (where a slow boot spends its time).
    sample_every: Option<Duration>,
    last_sample: Instant,
    /// `BWORLD_LIVE_EVERY=<seconds>`: print the live object and list counts and the lifetime counters that often (real time),
    /// so a run's object population can be compared with DreamDaemon's (`runtime/tools/bench_tick.py --live`).
    live_every: Option<Duration>,
    live_started: Instant,
    last_live: Instant,
    /// `BVM_FIBER_DUMP=<tick>[,<tick>...]`: when the clock first reaches each tick, print every parked fiber (proc stack, wake-up tick)
    /// and the count of ready ones. Where a run that never finishes is waiting.
    fiber_dumps: Vec<f32>,
    /// `BVM_PROFILE=1`: the counters at the last system init line; the next one prints the window between them for the systems
    /// named in `BVM_PROFILE_SYSTEMS` (comma-separated, default `Atoms,Static entries`).
    profile_base: Option<rustydream_bvm::Counters>,
    /// With a port open: world-thread time spent answering the network and running fibers in [`Self::serve`] (not sleeping
    /// between ticks), for the per-tick cost with N clients (`tests/net_login.rs` `synthetic_clients`).
    pub serve_busy: Duration,
}

#[derive(Debug, Default)]
pub struct BootOutcome {
    pub global_init: Option<Failure>,
    pub global_init_seconds: f64,
    pub map: Option<MapReport>,
    pub map_seconds: f64,
    pub world_new_started: bool,
    pub world_new_returned: bool,
    pub world_new_failure: Option<Failure>,
    pub ready_at_tick: Option<f32>,
    pub timed_out: bool,
    pub idle: bool,
    pub ticks: f32,
}

impl Runner {
    pub fn new(vm: Vm, world: World) -> Self {
        let mut vm = vm;
        crate::aot::install(&mut vm);
        crate::infercheck::install();
        if vm.stackprof.is_some() {
            crate::stackdump::enable_ext();
        }
        Self { vm, world, queue: BTreeMap::new(), seq: 0, now: 0.0, failures: Vec::new(), fibers_run: 0, suspended: Default::default(), suspended_peak: 0, suspended_depth_peak: 0, slices: 0, main_done: None, sample_every: std::env::var("BWORLD_SAMPLE").ok().and_then(|s| s.parse::<f64>().ok()).map(Duration::from_secs_f64), last_sample: Instant::now(), live_every: std::env::var("BWORLD_LIVE_EVERY").ok().and_then(|s| s.parse::<f64>().ok()).map(Duration::from_secs_f64), live_started: Instant::now(), last_live: Instant::now(), fiber_dumps: std::env::var("BVM_FIBER_DUMP").map(|s| { let mut v: Vec<f32> = s.split(',').filter_map(|t| t.trim().parse().ok()).collect(); v.sort_by(|a, b| b.total_cmp(a)); v }).unwrap_or_default(), profile_base: None, serve_busy: Duration::ZERO }
    }

    fn failure(&self, e: &VmError) -> Failure {
        Failure {
            when_tick: self.now,
            proc: e.proc,
            proc_label: e.proc.map_or_else(|| "?".into(), |p| self.world.proc_label(p)),
            pc: e.pc,
            message: e.message.clone(),
            unimplemented_opcode: e.unimplemented,
        }
    }

    /// `suspended`: the fiber stopped in the middle of its code (a sleep, a yield, a nested call that slept) rather than not having
    /// started (a spawn): it would hold a native stack of its own (`runtime/docs/aot.md` "Native bodies", the peak count).
    fn enqueue(&mut self, at: f32, fiber: Box<Fiber>, main: bool, suspended: bool) {
        let at = if at.is_nan() || at < self.now { self.now } else { at };
        self.seq += 1;
        if suspended {
            self.suspended.insert(self.seq);
            self.suspended_peak = self.suspended_peak.max(self.suspended.len());
            self.suspended_depth_peak = self.suspended_depth_peak.max(fiber.backtrace().len());
        }
        self.queue.insert((at.to_bits(), self.seq), (fiber, main));
    }

    /// The most fibers suspended in the middle of their code at once, and the deepest of them (frames).
    pub fn suspended_peak(&self) -> (usize, usize) {
        (self.suspended_peak, self.suspended_depth_peak)
    }

    pub fn live_fibers(&self) -> usize {
        self.queue.len()
    }

    /// Global and static initializers.
    pub fn global_init(&mut self) -> Result<(), Failure> {
        match self.vm.run_global_init(&mut self.world) {
            Ok(()) => Ok(()),
            Err(e) => Err(self.failure(&e)),
        }
    }

    /// Queue a call; it runs when `drain` reaches it.
    pub fn call(&mut self, proc: ProcId, src: Value, args: Vec<Value>, main: bool) {
        let fiber = self.vm.spawn_call(&mut self.world, proc, src, Value::Null, args);
        self.enqueue(self.now, fiber, main, false);
    }

    /// Run fibers on the world clock until the queue is empty, `deadline`
    /// passes, or `stop` says so. Returns true when it stopped for the deadline.
    pub fn drain(&mut self, deadline: Option<Instant>, max_tick: Option<f32>, stop_when_main_ends: bool) -> bool {
        loop {
            if deadline.is_some_and(|d| Instant::now() >= d) {
                // Say what every queued fiber is doing: this is where a run that does not finish is stuck.
                self.dump_fibers(self.now, None);
                return true;
            }
            let Some((&key, _)) = self.queue.iter().next() else { return false };
            let (mut fiber, main) = self.queue.remove(&key).expect("key just read");
            let t = f32::from_bits(key.0);
            // Walk steps due by then run first, each on its own tick, before the fibers of that tick (host corpus `walk_family`).
            while let Some(w) = self.world.next_walk_at().filter(|w| *w <= t && !max_tick.is_some_and(|m| *w > m)) {
                if w > self.now {
                    self.now = w;
                    self.world.begin_tick();
                }
                self.world.time = self.now;
                let now = self.now;
                for message in self.world.step_walks(&mut self.vm, now) {
                    self.failures.push(Failure { when_tick: now, proc: None, proc_label: "walk".into(), pc: 0, message, unimplemented_opcode: None });
                }
            }
            // A fiber due after the requested stop stays queued and the clock stays where it is (a served world follows the
            // wall clock: it must not run ahead to the next wake-up).
            if max_tick.is_some_and(|m| t > m) {
                self.queue.insert(key, (fiber, main));
                return false;
            }
            if t > self.now {
                // With a port open the clock follows the wall clock, and the network queue is drained at each tick.
                if self.world.net.is_some() {
                    if self.pace(t, deadline) {
                        self.queue.insert(key, (fiber, main));
                        return true;
                    }
                }
                if self.world.digest.as_ref().is_some_and(|d| d.ticks.first().is_some_and(|k| *k < t)) {
                    self.take_tick_digests(t);
                }
                self.now = t;
                self.world.begin_tick();
                if self.world.net.is_some() {
                    self.poll_net();
                }
            }
            while self.fiber_dumps.last().is_some_and(|d| self.now >= *d) {
                let at = self.fiber_dumps.pop().unwrap_or(0.0);
                self.dump_fibers(at, Some((&fiber, main, t)));
            }
            if max_tick.is_some_and(|m| self.now > m) {
                self.queue.insert(key, (fiber, main));
                return false;
            }
            self.world.time = self.now;
            self.slices += 1;
            self.suspended.remove(&key.1);
            SLICE_STARTED_MS.store(epoch().elapsed().as_millis() as u64 + 1, std::sync::atomic::Ordering::Relaxed);
            // A digest run yields only when a fiber sleeps or ends (`digest.rs`: the interleaving may not depend on instruction counts).
            let budget = if self.world.digest.is_some() { u64::MAX } else { SLICE };
            let out = self.vm.run(&mut self.world, &mut fiber, budget);
            SLICE_STARTED_MS.store(0, std::sync::atomic::Ordering::Relaxed);
            if self.world.digest.as_ref().is_some_and(|d| !d.marks.is_empty()) {
                self.take_digests();
            }
            if !self.world.profile_marks.is_empty() {
                self.profile_windows();
            }
            if !self.world.profile_requests.is_empty() {
                self.profile_requests();
            }
            if self.live_every.is_some_and(|e| self.last_live.elapsed() >= e) {
                self.last_live = Instant::now();
                self.print_live();
            }
            for (delay, child) in fiber.take_spawned() {
                self.enqueue(self.now + delay.max(0.0), child, false, false);
            }
            for (delay, child) in self.vm.take_detached() {
                self.enqueue(self.now + delay.max(0.0), child, false, true);
            }
            match out {
                Ok(Outcome::Done(_)) => {
                    self.fibers_run += 1;
                    if main {
                        self.main_done = Some(true);
                        if stop_when_main_ends {
                            return false;
                        }
                    }
                }
                Ok(Outcome::Sleep(d)) => {
                    // A sleep ends on a tick boundary no earlier than the next tick.
                    let wake = self.now + d.max(0.0);
                    self.enqueue(wake, fiber, main, true);
                }
                Ok(Outcome::Yield) => {
                    if self.sample_every.is_some_and(|e| self.last_sample.elapsed() >= e) {
                        self.last_sample = Instant::now();
                        let frames = fiber.backtrace();
                        let top: Vec<String> = frames.iter().rev().take(5).map(|(p, pc)| format!("{} pc {pc}", self.world.proc_label(*p))).collect();
                        eprintln!("[boot-image] sample at tick {}: {}", self.now, top.join(" <- "));
                    }
                    self.enqueue(self.now, fiber, main, true)
                }
                Err(e) => {
                    self.fibers_run += 1;
                    let f = self.failure(&e);
                    self.failures.push(f);
                    if main {
                        self.main_done = Some(false);
                        if stop_when_main_ends {
                            return false;
                        }
                    }
                }
            }
        }
    }

    /// Run a call to its end now, on the world thread, and return its value: what the server does for a proc it calls and
    /// waits on (`world/Topic` for a query). A call that sleeps or runs past one slice goes on in the queue and gives `None`, as
    /// does one that fails (its failure is recorded like any fiber's).
    pub fn call_now(&mut self, proc: ProcId, src: Value, args: Vec<Value>) -> Option<Value> {
        self.call_now_as(proc, src, Value::Null, args)
    }

    /// [`Self::call_now`] with `usr` set: what a client's input runs as (its mob).
    pub fn call_now_as(&mut self, proc: ProcId, src: Value, usr: Value, args: Vec<Value>) -> Option<Value> {
        self.world.time = self.now;
        let mut fiber = self.vm.spawn_call(&mut self.world, proc, src, usr, args);
        SLICE_STARTED_MS.store(epoch().elapsed().as_millis() as u64 + 1, std::sync::atomic::Ordering::Relaxed);
        let out = self.vm.run(&mut self.world, &mut fiber, SLICE);
        SLICE_STARTED_MS.store(0, std::sync::atomic::Ordering::Relaxed);
        for (delay, child) in fiber.take_spawned() {
            self.enqueue(self.now + delay.max(0.0), child, false, false);
        }
        for (delay, child) in self.vm.take_detached() {
            self.enqueue(self.now + delay.max(0.0), child, false, true);
        }
        match out {
            Ok(Outcome::Done(v)) => {
                self.fibers_run += 1;
                Some(v)
            }
            Ok(Outcome::Sleep(d)) => {
                self.enqueue(self.now + d.max(0.0), fiber, false, true);
                None
            }
            Ok(Outcome::Yield) => {
                self.enqueue(self.now, fiber, false, true);
                None
            }
            Err(e) => {
                self.fibers_run += 1;
                let f = self.failure(&e);
                self.failures.push(f);
                None
            }
        }
    }

    /// Answer the network on the world thread (`net.rs`): what the I/O side queued joins the inbox, then events are answered
    /// round-robin across clients under the per-tick input budget. Runs at every tick boundary while a port is open, and
    /// from [`Self::serve`] / [`Self::pace`] whenever an event wakes the world thread.
    pub fn poll_net(&mut self) {
        if self.world.net.is_none() {
            return;
        }
        for (connection, mob) in std::mem::take(&mut self.world.clients.kicked) {
            crate::client::logout(self, connection, Some(mob));
        }
        let Some(net) = self.world.net.as_mut() else { return };
        net.collect();
        loop {
            let Some((event, arrived)) = self.world.net.as_mut().and_then(crate::net::Net::next_event) else { break };
            crate::net::handle_event(self, event, arrived);
        }
        // A login runs `client/New` and `mob/Login` synchronously (`client.rs`): what they `spawn` waits in the VM's detached
        // list; it joins the queue here, since no fiber of the queue may run to collect it.
        for (delay, child) in self.vm.take_detached() {
            self.enqueue(self.now + delay.max(0.0), child, false, true);
        }
    }

    /// The world thread's idle wait with a port open: block until a network event arrives (it wakes the thread at once)
    /// or `until` comes. Nothing polls: there is no sleep interval in the input path.
    fn idle_until(&mut self, until: Instant) {
        // What this burst changed on the map goes out before the wait (`mapnet.rs`); marks held back by the publish interval
        // wake the thread when they are due.
        self.world.map_publish(None);
        let until = self.world.map_publish_due().map_or(until, |due| until.min(due));
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        match self.world.net.as_mut() {
            Some(net) => net.wait(left),
            None => std::thread::sleep(left),
        }
    }

    /// Wait (answering the network meanwhile) until the wall clock reaches world time `t`, counted from when the port opened.
    /// True when `deadline` came first.
    fn pace(&mut self, t: f32, deadline: Option<Instant>) -> bool {
        let now = self.now;
        let Some(net) = self.world.net.as_mut() else { return false };
        let (wall0, time0) = *net.anchor.get_or_insert((Instant::now(), now));
        let due = wall0 + Duration::from_secs_f64(f64::from((t - time0).max(0.0)) / 10.0);
        loop {
            let at = Instant::now();
            if at >= due {
                return false;
            }
            if deadline.is_some_and(|d| at >= d) {
                return true;
            }
            self.poll_net();
            let until = deadline.map_or(due, |d| d.min(due));
            self.idle_until(until);
        }
    }

    /// Serve with a port open until `deadline` or until `stop` says so, also while no fiber is queued: the clock moves one
    /// `tick_lag` at a time with the wall clock, the network queue is drained each tick, then every fiber due by then runs.
    /// Returns the ticks served.
    pub fn serve(&mut self, deadline: Instant, mut stop: impl FnMut(&Self) -> bool) -> u64 {
        let lag = if self.world.image.world.tick_lag_ms == 0 { 1.0 } else { self.world.image.world.tick_lag_ms as f32 / 100.0 };
        let now = self.now;
        let (wall0, time0) = match self.world.net.as_mut() {
            Some(net) => *net.anchor.get_or_insert((Instant::now(), now)),
            None => (Instant::now(), now),
        };
        let mut ticks = 0;
        while Instant::now() < deadline && !stop(self) {
            let busy = Instant::now();
            self.poll_net();
            let elapsed = wall0.elapsed().as_secs_f32() * 10.0;
            let due = time0 + lag * (elapsed / lag).floor();
            if due > self.now {
                self.now = due;
                self.world.time = due;
                self.world.begin_tick();
                // Inputs held back by last tick's budget are answered first in this one.
                self.poll_net();
                ticks += 1;
            }
            let over = self.drain(Some(deadline), Some(self.now), false);
            self.serve_busy += busy.elapsed();
            if over {
                break;
            }
            let next = wall0 + Duration::from_secs_f32((self.now - time0 + lag).max(0.0) / 10.0);
            self.idle_until(next.min(deadline));
        }
        ticks
    }

    /// One `[live]` line: objects that exist (not freed, not deleted), tombstones, lists, and the lifetime counters.
    pub fn print_live(&mut self) {
        let mut live = 0usize;
        let mut tombstones = 0usize;
        for o in &self.world.objects {
            if o.freed {
                continue;
            }
            if o.deleted {
                tombstones += 1;
            } else {
                live += 1;
            }
        }
        let lists = self.world.lists.live();
        let s = &self.vm.lifetime;
        eprintln!(
            "[live] t={:.0}s world_time={} objects={live} tombstones={tombstones} lists={lists} freed_objects={} freed_lists={} gc_dels={} deleted={} resurrected={} kept={} reclaims={} cheap={} scanned={} stops={} on_store={} table={} kept_list={} underflows={}",
            self.live_started.elapsed().as_secs_f64(),
            self.now,
            s.objects_freed,
            s.lists_freed,
            s.gc_dels,
            s.deleted,
            s.resurrected,
            s.kept_by_temporaries,
            s.reclaims,
            s.reclaims_cheap,
            s.scanned,
            s.scan_stops,
            s.kept_on_store,
            self.world.lists.rc.zero.len(),
            self.vm.kept_len(),
            self.world.lists.rc.underflows
        );
        self.world.ext_report("since boot");
    }

    /// The whole sequence. `log` receives one line per stage.
    pub fn boot(&mut self, timeout: Option<Duration>, max_tick: Option<f32>, exit_after_ready: bool, mut log: impl FnMut(&str)) -> BootOutcome {
        let started = Instant::now();
        let deadline = timeout.map(|t| started + t);
        let mut out = BootOutcome::default();

        let t = Instant::now();
        let r = self.global_init();
        out.global_init_seconds = t.elapsed().as_secs_f64();
        self.dump_stack_window("_global_init");
        match r {
            Ok(()) => log(&format!("global initializers ran in {:.2}s", out.global_init_seconds)),
            Err(f) => {
                log(&format!(
                    "global initializers FAILED after {:.2}s in {} (pc {}): {}",
                    out.global_init_seconds, f.proc_label, f.pc, f.message
                ));
                out.global_init = Some(f);
            }
        }

        let t = Instant::now();
        let report = self.world.instantiate_map(&mut self.vm);
        out.map_seconds = t.elapsed().as_secs_f64();
        out.map = Some(report);
        self.dump_stack_window("_map");

        if out.global_init.is_some() {
            log("world/New() not started: the global initializers did not finish");
            return out;
        }
        let Some(new_proc) = self.vm.find_world_proc(b"New") else {
            log("world/New() not started: the image has no /world/New");
            return out;
        };
        out.world_new_started = true;
        let failures_before = self.failures.len();
        log(&format!("calling world/New() ({})", self.world.proc_label(new_proc)));
        self.call(new_proc, Value::Obj(WORLD_OBJ), Vec::new(), true);
        // Run until world/New() returns (its fiber leaves the queue after finishing
        // or sleeping; the first Done counter change marks the return), then on.
        let timed_out = self.drain(deadline, max_tick, exit_after_ready);
        if max_tick.is_some_and(|m| self.now > m) || (!timed_out && max_tick.is_some() && !self.queue.is_empty()) {
            log(&format!("stopped at the requested tick {} (BWORLD_MAX_TICK); the clock reads {}", max_tick.unwrap_or(0.0), self.now));
            self.dump_fibers(self.now, None);
        }
        out.timed_out = timed_out;
        out.idle = self.queue.is_empty();
        out.ticks = self.now;
        if self.failures.len() > failures_before {
            out.world_new_failure = Some(self.failures[failures_before].clone());
        }
        out.world_new_returned = self.main_done == Some(true);
        if out.world_new_returned {
            out.ready_at_tick = Some(self.now);
        }
        out
    }

    /// Print every queued fiber (the one just taken off the queue first): wake-up tick, ready or parked, proc stack innermost first.
    pub fn dump_fibers(&self, at: f32, current: Option<(&Fiber, bool, f32)>) {
        let ready = self.queue.keys().filter(|k| f32::from_bits(k.0) <= self.now).count() + usize::from(current.is_some());
        eprintln!(
            "[fiber-dump] requested tick {at}, clock {} (world.time), {} fibers queued, {ready} ready now",
            self.now,
            self.queue.len() + usize::from(current.is_some())
        );
        let print = |f: &Fiber, main: bool, wake: f32| {
            let frames = f.backtrace();
            eprintln!(
                "[fiber-dump] {}fiber wakes at {wake} ({}), {} frames:",
                if main { "main " } else { "" },
                if wake <= self.now { "ready" } else { "parked" },
                frames.len()
            );
            for (p, pc) in frames.iter().rev().take(16) {
                eprintln!("[fiber-dump]     {} pc {pc}", self.world.proc_label(*p));
            }
        };
        if let Some((f, main, wake)) = current {
            print(f, main, wake);
        }
        for (k, (f, main)) in self.queue.iter() {
            print(f, *main, f32::from_bits(k.0));
        }
    }

    /// Opcode counters from the interpreter, named, most used first.
    pub fn unimplemented_opcodes(&self) -> Vec<(u32, &'static str, u64)> {
        let mut v: Vec<_> = self
            .vm
            .counters
            .unimplemented
            .iter()
            .map(|(op, n)| (*op, ops::lookup(*op).map_or("?", |r| r.name), *n))
            .collect();
        v.sort_by(|a, b| b.2.cmp(&a.2));
        v
    }

    /// Every distinct runtime-error site of the run: `(count, proc label, pc, caller label, message)`, most frequent first.
    /// This is the work list for both lanes: each row is one place the interpreter or the host gave up.
    pub fn error_sites(&self) -> Vec<(u64, String, usize, String, String)> {
        let label = |p: u32| if p == u32::MAX { "-".to_string() } else { self.world.proc_label(ProcId(p)) };
        let mut v: Vec<_> = self
            .vm
            .counters
            .errors
            .iter()
            .map(|((p, pc, c, m), n)| (*n, label(*p), *pc, label(*c), m.clone()))
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v
    }

    pub fn host_builtin_calls(&self) -> Vec<(u32, &'static str, u64)> {
        let mut v: Vec<_> = self
            .vm
            .counters
            .host_calls
            .iter()
            .map(|(op, n)| (*op, ops::lookup(*op).map_or("?", |r| r.name), *n))
            .collect();
        v.sort_by(|a, b| b.2.cmp(&a.2));
        v
    }
}

#[allow(dead_code)]
fn _assert_send(_: ObjId) {}

impl Runner {
    /// Apply the `world.Profile()` calls of the last slice (`host.rs`). Between slices no nested call is running, so the profiler
    /// can start with an empty outer stack. Starting needs `BVM_PROFILE_STACKS` (the directory the windows go to).
    fn profile_requests(&mut self) {
        use crate::world::ProfileRequest as R;
        for r in std::mem::take(&mut self.world.profile_requests) {
            match r {
                R::Start => {
                    if self.vm.stackprof.is_none() {
                        self.vm.stackprof = rustydream_bvm::stackprof::StackProf::from_env();
                        if self.vm.stackprof.is_none() {
                            continue;
                        }
                        crate::stackdump::enable_ext();
                        eprintln!("[profile] world.Profile() started the profiler at world time {}", self.now);
                    }
                    self.vm.profile = true;
                }
                R::Stop => self.vm.profile = false,
                R::Clear => {
                    if let Some(sp) = self.vm.stackprof.as_mut() {
                        sp.clear_window(&self.vm.counters.proc_calls);
                        crate::stackdump::restart_window_clock();
                    }
                }
                R::Dump => self.dump_stack_window("Profile"),
            }
        }
    }

    /// Print the profile window that each recorded system init line closes (`BVM_PROFILE=1`): DM procs by self time with call
    /// counts, opcodes by time with run counts, and the host built-ins (host-class opcodes) by time. Windows end at the slice
    /// that wrote the line, so a window is exact to one slice (`SLICE` instructions).
    fn profile_windows(&mut self) {
        let marks = std::mem::take(&mut self.world.profile_marks);
        if self.vm.stackprof.is_some() {
            // The boot profile's windows (`stackdump.rs`) cover every system, not only `BVM_PROFILE_SYSTEMS`.
            self.dump_stack_window(&marks.join("+"));
        }
        let want: Vec<String> = std::env::var("BVM_PROFILE_SYSTEMS")
            .unwrap_or_else(|_| "Atoms,Static entries".into())
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        let now = self.vm.counters.clone();
        let base = self.profile_base.take().unwrap_or_default();
        for name in &marks {
            if !want.iter().any(|w| w == name) {
                continue;
            }
            let get = |v: &Vec<(u64, u64)>, i: usize| v.get(i).copied().unwrap_or((0, 0));
            let mut ops: Vec<(usize, u64, u64)> = (0..now.op_nanos.len())
                .map(|i| (i, (get(&now.op_nanos, i).0 - get(&base.op_nanos, i).0) * 64, now.executed[i] - base.executed.get(i).copied().unwrap_or(0)))
                .filter(|e| e.1 > 0)
                .collect();
            ops.sort_by(|a, b| b.1.cmp(&a.1));
            let total: u64 = ops.iter().map(|e| e.1).sum();
            eprintln!("[profile] window `{name}`: {:.0} ms sampled in the VM", total as f64 / 1e6);
            eprintln!("[profile] `{name}` DM procs by self time (sampled, estimated ms, calls):");
            let mut procs: Vec<(u32, u64, u64)> = now
                .proc_nanos
                .iter()
                .map(|(p, n)| (*p, (n - base.proc_nanos.get(p).copied().unwrap_or(0)) * 64, now.proc_calls.get(p).copied().unwrap_or(0) - base.proc_calls.get(p).copied().unwrap_or(0)))
                .filter(|e| e.1 > 0)
                .collect();
            procs.sort_by(|a, b| b.1.cmp(&a.1));
            for (p, ns, calls) in procs.iter().take(25) {
                eprintln!("[profile]   {:>8.1} ms {:>9} calls {}", *ns as f64 / 1e6, calls, self.world.proc_label(rustydream_image::ProcId(*p)));
            }
            eprintln!("[profile] `{name}` opcodes by time (sampled, estimated ms, runs):");
            for (op, ns, n) in ops.iter().take(20) {
                eprintln!("[profile]   {:>8.1} ms {:>10} runs {:#x} {}", *ns as f64 / 1e6, n, op, rustydream_bvm::ops::lookup(*op as u32).map_or("?", |r| r.name));
            }
            if rustydream_bvm::COUNT_ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed) {
                let mut al: Vec<(usize, u64)> = (0..now.op_allocs.len())
                    .map(|i| (i, now.op_allocs[i] - base.op_allocs.get(i).copied().unwrap_or(0)))
                    .filter(|e| e.1 > 0)
                    .collect();
                al.sort_by(|a, b| b.1.cmp(&a.1));
                let all: u64 = al.iter().map(|e| e.1).sum();
                eprintln!("[profile] `{name}` heap allocations by opcode ({all} in all; nested calls run synchronously count under their opcode):");
                for (op, n) in al.iter().take(15) {
                    let runs = now.executed.get(*op).copied().unwrap_or(0) - base.executed.get(*op).copied().unwrap_or(0);
                    eprintln!("[profile]   {:>10} allocations {:>6.2} per run {:#x} {}", n, *n as f64 / runs.max(1) as f64, op, rustydream_bvm::ops::lookup(*op as u32).map_or("?", |r| r.name));
                }
            }
            if rustydream_bvm::COUNT_ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed) {
                let mut al: Vec<(usize, u64)> = (0..now.op_lists.len())
                    .map(|i| (i, now.op_lists[i] - base.op_lists.get(i).copied().unwrap_or(0)))
                    .filter(|e| e.1 > 0)
                    .collect();
                al.sort_by(|a, b| b.1.cmp(&a.1));
                let all: u64 = al.iter().map(|e| e.1).sum();
                eprintln!("[profile] `{name}` lists made by opcode ({all} in all; host reads such as `vars` and `contents` included):");
                for (op, n) in al.iter().take(12) {
                    let runs = now.executed.get(*op).copied().unwrap_or(0) - base.executed.get(*op).copied().unwrap_or(0);
                    eprintln!("[profile]   {:>10} lists {:>6.3} per run {:#x} {}", n, *n as f64 / runs.max(1) as f64, op, rustydream_bvm::ops::lookup(*op as u32).map_or("?", |r| r.name));
                }
            }
            eprintln!("[profile] `{name}` GetVar/SetVar by variable kind (sampled, estimated ms, est. runs, ns each):");
            let mut kinds: Vec<(&(&str, &str), u64, u64)> = now
                .var_nanos
                .iter()
                .map(|(k, v)| {
                    let b = base.var_nanos.get(k).copied().unwrap_or((0, 0));
                    (k, (v.0 - b.0) * 64, (v.1 - b.1) * 64)
                })
                .filter(|e| e.1 > 0)
                .collect();
            kinds.sort_by(|a, b| b.1.cmp(&a.1));
            for (k, ns, n) in kinds.iter().take(14) {
                eprintln!("[profile]   {:>8.1} ms {:>10} {} {} ({:.0} ns)", *ns as f64 / 1e6, n, k.0, k.1, *ns as f64 / (*n).max(1) as f64);
            }
            eprintln!("[profile] `{name}` field writes by name (sampled, estimated ms, est. runs, ns each):");
            let mut fw: Vec<(rustydream_image::StrId, u64, u64)> = now
                .field_write_nanos
                .iter()
                .map(|(k, v)| {
                    let b = base.field_write_nanos.get(k).copied().unwrap_or((0, 0));
                    (*k, (v.0 - b.0) * 64, (v.1 - b.1) * 64)
                })
                .filter(|e| e.1 > 0)
                .collect();
            fw.sort_by(|a, b| b.1.cmp(&a.1));
            for (k, ns, n) in fw.iter().take(10) {
                eprintln!("[profile]   {:>8.1} ms {:>10} {} ({:.0} ns)", *ns as f64 / 1e6, n, String::from_utf8_lossy(self.world.image.string(*k)), *ns as f64 / (*n).max(1) as f64);
            }
            {
                let ic = |i: usize| now.field_ic[i] - base.field_ic[i];
                let (rh, rm, rs, wh, wm, ws) = (ic(0), ic(1), ic(2), ic(3), ic(4), ic(5));
                let pct = |a: u64, b: u64| 100.0 * a as f64 / (a + b).max(1) as f64;
                eprintln!(
                    "[profile] `{name}` field cache: reads {rh} hit, {rm} miss, {rs} by name (no slot): {:.1} % hit; writes {wh} hit, {wm} miss, {ws} by name: {:.1} % hit; {} evictions",
                    pct(rh, rm + rs),
                    pct(wh, wm + ws),
                    now.field_ic_evictions - base.field_ic_evictions
                );
                let sites = self.vm.field_ic_sites();
                let poly = sites.iter().filter(|e| e.2 > e.1 / 16 && e.2 > 64).count();
                eprintln!("[profile] `{name}` field cache sites (whole run so far): {} sites, {} with misses over 1/16 of hits", sites.len(), poly);
                let mut slow: Vec<(rustydream_image::StrId, u64)> = now
                    .field_slow_names
                    .iter()
                    .map(|(k, v)| (*k, v - base.field_slow_names.get(k).copied().unwrap_or(0)))
                    .filter(|e| e.1 > 0)
                    .collect();
                slow.sort_by(|a, b| b.1.cmp(&a.1));
                let row: Vec<String> = slow.iter().take(12).map(|(k, n)| format!("{} {n}", String::from_utf8_lossy(self.world.image.string(*k)))).collect();
                eprintln!("[profile] `{name}` field reads by name: {}", row.join(", "));
                let st = self.world.storage_report();
                eprintln!("[profile] `{name}` object storage: {st}");
            }
            eprintln!("[profile] `{name}` host built-ins by time (sampled, estimated ms, calls):");
            for (op, ns, n) in ops.iter().filter(|e| rustydream_bvm::ops::lookup(e.0 as u32).is_some_and(|r| r.class == rustydream_bvm::ops::Class::Host)).take(15) {
                eprintln!("[profile]   {:>8.1} ms {:>10} calls {:#x} {}", *ns as f64 / 1e6, n, op, rustydream_bvm::ops::lookup(*op as u32).map_or("?", |r| r.name));
            }
        }
        self.profile_base = Some(now);
    }
}

impl Runner {
    /// The instructions around a failure, for the log: `pc` is the one that failed.
    pub fn window(&self, f: &Failure, radius: usize) -> Vec<String> {
        let Some(p) = f.proc else { return Vec::new() };
        let code = &self.world.image.procs[p.index()].code;
        let lo = f.pc.saturating_sub(radius);
        let hi = (f.pc + radius + 1).min(code.len());
        (lo..hi)
            .map(|i| {
                let insn = &code[i];
                let name = ops::lookup(insn.opcode).map_or("?", |r| r.name);
                let mark = if i == f.pc { ">>" } else { "  " };
                format!("{mark} {i:6} {:#x} {name} {:?}", insn.opcode, insn.operands)
            })
            .collect()
    }
}
