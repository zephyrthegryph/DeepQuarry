//! A tiny cooperative scheduler: fibers ordered by (wake time, arrival order).
//!
//! The interpreter never blocks. `sleep` and `spawn` come back from
//! [`Vm::run`] as data; this is the smallest clock that honours them, enough
//! for tests and for a host that has no scheduler of its own. Time is in the
//! units `sleep()` is given in (ticks).

use std::collections::BTreeMap;

use rustydream_image::ProcId;

use crate::host::Host;
use crate::value::Value;
use crate::vm::{Fiber, Outcome, Vm, VmError};

/// Instructions one fiber may run before it is forced to yield (a runaway loop guard).
pub const DEFAULT_SLICE: u64 = 50_000_000;

#[derive(Default)]
pub struct Scheduler {
    now: f32,
    seq: u64,
    queue: BTreeMap<(u32, u64), (Box<Fiber>, bool)>,
    /// Instruction budget per slice.
    pub slice: Option<u64>,
}

impl Scheduler {
    pub fn new() -> Scheduler {
        Scheduler::default()
    }

    pub fn now(&self) -> f32 {
        self.now
    }

    pub fn is_idle(&self) -> bool {
        self.queue.is_empty()
    }

    fn insert(&mut self, at: f32, fiber: Box<Fiber>, main: bool) {
        let at = if at.is_nan() || at < self.now { self.now } else { at };
        self.seq += 1;
        self.queue.insert((at.to_bits(), self.seq), (fiber, main));
    }

    /// Queue a fiber to run `delay` from now.
    pub fn spawn(&mut self, fiber: Box<Fiber>, delay: f32) {
        let at = self.now + delay.max(0.0);
        self.insert(at, fiber, false);
    }

    /// Run the next ready fiber for one slice. `Ok(Some(v))` when the main fiber finished.
    fn step<H: Host>(&mut self, vm: &mut Vm, host: &mut H) -> Result<Option<Option<Value>>, VmError> {
        let Some((&key, _)) = self.queue.iter().next() else { return Ok(None) };
        let (mut fiber, main) = self.queue.remove(&key).unwrap();
        let t = f32::from_bits(key.0);
        if t > self.now {
            self.now = t;
        }
        host.set_clock(self.now);
        let out = vm.run(host, &mut fiber, self.slice.unwrap_or(DEFAULT_SLICE));
        let mut spawned = fiber.take_spawned();
        spawned.extend(vm.take_detached());
        for (d, child) in spawned {
            self.spawn(child, d);
        }
        match out? {
            Outcome::Done(v) => Ok(Some(if main { Some(v) } else { None })),
            Outcome::Sleep(d) => {
                let at = self.now + d.max(0.0);
                self.insert(at, fiber, main);
                Ok(Some(None))
            }
            Outcome::Yield => {
                self.insert(self.now, fiber, main);
                Ok(Some(None))
            }
        }
    }

    /// Run until the queue is empty.
    pub fn drain<H: Host>(&mut self, vm: &mut Vm, host: &mut H) -> Result<(), VmError> {
        while self.step(vm, host)?.is_some() {}
        Ok(())
    }

    /// Call `proc` and run until it returns; other fibers run as the clock allows.
    pub fn call<H: Host>(&mut self, vm: &mut Vm, host: &mut H, proc: ProcId, src: Value, args: Vec<Value>) -> Result<Value, VmError> {
        let fiber = vm.spawn_call(host, proc, src, Value::Null, args);
        self.insert(self.now, fiber, true);
        loop {
            match self.step(vm, host)? {
                Some(Some(v)) => return Ok(v),
                Some(None) => {}
                None => return Ok(Value::Null),
            }
        }
    }
}

impl Vm {
    /// Run `proc` from a context that cannot wait (a host built-in making an object, an operator overload, a native calling DM).
    /// What DreamDaemon does when such a proc sleeps: the caller carries on at once with null and the callee goes on later on
    /// the world clock (as `set waitfor = FALSE`). The sleeping fiber, and anything the call spawned, goes to
    /// [`Vm::detached`] for the scheduler. A budget yield keeps running: the caller cannot go on until the proc returns or sleeps.
    pub fn call_sync<H: Host>(&mut self, host: &mut H, proc: ProcId, src: Value, args: Vec<Value>) -> Result<Value, VmError> {
        if let Some(i) = self.repl.slot(proc) {
            return self.call_sync_replaced(host, i, proc, src, args);
        }
        let mut fiber = self.spawn_call(host, proc, src, Value::Null, args);
        self.nest += 1;
        // Boot profile (`stackprof.rs`): the nested run's wall time, so the instruction that made the call is charged only its
        // own work. Calls nested inside this one are part of this time, so the total is set, not added to, when it returns.
        let timed = self.stackprof.as_ref().map(|s| (s.nested_ns, std::time::Instant::now()));
        let r = self.call_sync_run(host, proc, &mut fiber);
        if let (Some((before, t)), Some(sp)) = (timed, self.stackprof.as_mut()) {
            sp.nested_ns = before + t.elapsed().as_nanos() as u64;
        }
        self.nest -= 1;
        r
    }

    /// [`Self::call_sync`] with `usr` set: a built-in default that forwards a client's input (`/client/Click()`'s default
    /// calls the clicked atom's `Click()` as the client's mob).
    pub fn call_sync_as<H: Host>(&mut self, host: &mut H, proc: ProcId, src: Value, usr: Value, args: Vec<Value>) -> Result<Value, VmError> {
        if self.repl.slot(proc).is_some() {
            return self.call_sync(host, proc, src, args);
        }
        let mut fiber = self.spawn_call(host, proc, src, usr, args);
        self.nest += 1;
        let r = self.call_sync_run(host, proc, &mut fiber);
        self.nest -= 1;
        r
    }

    fn call_sync_run<H: Host>(&mut self, host: &mut H, proc: ProcId, fiber: &mut Box<Fiber>) -> Result<Value, VmError> {
        loop {
            let out = self.run(host, fiber, DEFAULT_SLICE);
            let spawned = fiber.take_spawned();
            self.detached.extend(spawned);
            match out? {
                Outcome::Done(v) => return Ok(v),
                Outcome::Yield => {}
                Outcome::Sleep(d) => {
                    let n = self.nested_sleeps.entry(proc.0).or_insert(0);
                    *n += 1;
                    if *n <= 3 && std::env::var_os("BVM_TRACE_NESTED_SLEEP").is_some() {
                        let frames: Vec<String> = fiber
                            .backtrace()
                            .iter()
                            .rev()
                            .take(8)
                            .map(|(p, pc)| format!("{} pc {pc}", self.proc_label(*p)))
                            .collect();
                        eprintln!("[bvm-nested-sleep] sleep({d}) inside a synchronous call: {}", frames.join(" <- "));
                    }
                    self.detached.push((d.max(0.0), std::mem::take(fiber)));
                    return Ok(Value::Null);
                }
            }
        }
    }

    /// The fibers nested calls left behind since the last take (see [`Vm::call_sync`]).
    pub fn take_detached(&mut self) -> Vec<(f32, Box<Fiber>)> {
        std::mem::take(&mut self.detached)
    }

    /// Run the image's global initializer (every global and static initial value).
    pub fn run_global_init<H: Host>(&mut self, host: &mut H) -> Result<(), VmError> {
        if let Some(p) = self.image.world.global_init {
            self.call_sync(host, p, Value::Null, Vec::new())?;
        }
        Ok(())
    }
}
