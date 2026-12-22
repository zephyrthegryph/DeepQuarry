//! Span profiler with platform CPU clocks. No sampling agent or elevation.
#[cfg(test)]
#[path = "../../../shared/test_scratch.rs"]
mod test_scratch;
mod cpu_bounds;
use cpu_bounds::{interval_bounds, sum_bounds, union_interval_bounds};
mod domain_bounds;
mod domain_complement;
pub use domain_complement::ComplementReport;
mod stage_domains;
pub use domain_bounds::{CpuDomain, CpuSelector, DomainCpuBounds};
pub use stage_domains::StageMap;
mod item;
pub use item::{item, ItemGuard};
mod allocator;
#[cfg(feature = "allocation-sites")]
pub mod allocation_sites;
mod clock;
pub mod thread_cpu;
mod internal_observer;
mod memory;
mod names;
mod thread_label;
mod trace_output;
mod worker;
mod writer;
pub use allocator::CountingAllocator;
use serde::Serialize;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::File,
    io::{BufReader, Write},
    marker::PhantomData,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicUsize},
        Arc, Mutex,
    },
    time::Instant,
};
pub use tracing;
pub use worker::{worker_lifetime, WorkerLifetime};

#[derive(Clone, Debug, Default, Serialize)]
pub struct StageReport {
    pub name: String,
    pub calls: u64,
    /// Item-only spans have wall/allocation evidence and no CPU acceptance data.
    pub cpu_measurement: &'static str,
    pub wall_s: f64,
    /// Sum of outermost same-name intervals per thread, including concurrency.
    pub wall_scope: &'static str,
    pub cpu_s: Option<f64>,
    pub max_thread_cpu_s: Option<f64>,
    pub exclusive_cpu_s: Option<f64>,
    pub max_thread_exclusive_cpu_s: Option<f64>,
    pub cpu_bounds_s: Option<clock::CpuBounds>,
    pub max_thread_cpu_bounds_s: Option<clock::CpuBounds>,
    pub exclusive_cpu_bounds_s: Option<clock::CpuBounds>,
    pub max_thread_exclusive_cpu_bounds_s: Option<clock::CpuBounds>,
    pub coarse_thread_cpu_s: Option<f64>,
    pub coarse_max_thread_cpu_s: Option<f64>,
    pub coarse_exclusive_thread_cpu_s: Option<f64>,
    pub allocations: u64,
    pub allocated_bytes: u64,
    pub allocation_scope: &'static str,
    pub peak_live_bytes: u64,
    pub peak_live_scope: &'static str,
    /// Sampled current process PrivateUsage while this stage was active.
    /// Overlapping stages observe the same process; this is not attributable.
    pub sampled_peak_private_bytes: Option<u64>,
    pub sampled_private_scope: &'static str,
    pub private_memory_samples: u64,
    pub private_memory_failed_samples: u64,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
    pub io_blocked_s: Option<f64>,
    /// Wall time inside annotated synchronous I/O calls, not blocked time.
    pub io_call_elapsed_s: Option<f64>,
    pub io_calls: u64,
    pub io_failed_calls: u64,
    pub io_scope: &'static str,
    pub attributed_read_bytes: u64,
    pub attributed_write_bytes: u64,
}

fn critical_stage<'a>(
    stages: &'a [StageReport],
    selector: &str,
) -> Option<(&'a StageReport, bool)> {
    let (name, exclusive) = selector
        .strip_prefix("exclusive:")
        .map_or((selector, false), |n| (n, true));
    Some((stages.iter().find(|stage| stage.name == name)?, exclusive))
}
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub schema: u32,
    pub wall_s: f64,
    pub wall_scope: &'static str,
    pub critical_path_cpu_s: Option<f64>,
    pub critical_path_stages: Vec<String>,
    pub total_cpu_s: Option<f64>,
    pub covered_thread_cpu_s: Option<f64>,
    pub critical_path_cpu_bounds_s: Option<clock::CpuBounds>,
    pub covered_thread_cpu_bounds_s: Option<clock::CpuBounds>,
    pub cpu_crosscheck_ratio_bounds: Option<clock::CpuBounds>,
    pub cpu_bounds_method: &'static str,
    pub covered_cpu_bounds_method: &'static str,
    pub cpu_bounds_quantum_s: f64,
    pub peak_private_bytes: Option<u64>,
    pub peak_private_scope: &'static str,
    pub peak_allocator_live_bytes: u64,
    pub peak_allocator_live_scope: &'static str,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
    pub allocation_counting: bool,
    pub calibration: clock::Calibration,
    pub cpu_crosscheck_ratio: Option<f64>,
    pub cpu_precision_scope: &'static str,
    pub coarse_covered_thread_cpu_s: Option<f64>,
    pub coarse_cpu_crosscheck_ratio: Option<f64>,
    pub thread_calibrations: Vec<clock::ThreadCalibration>,
    pub cpu_conversion_complete: bool,
    pub cpu_folded_omitted_threads: Vec<String>,
    pub stages: Vec<StageReport>,
    pub coverage_notes: Vec<String>,
    pub private_memory_sample_interval_ms: Option<u64>,
    pub trace_output: trace_output::Metadata,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub domain_cpu_bounds: BTreeMap<String, DomainCpuBounds>,
    pub annotated_io_wait: AnnotatedIoWait,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub domain_cpu_selectors: BTreeMap<String, Vec<String>>,
}
#[derive(Default)]
struct Entry {
    report: StageReport,
    threads: BTreeMap<String, u64>,
    intervals: BTreeMap<String, Vec<clock::CpuInterval>>,
    exclusive_intervals: BTreeMap<String, Vec<clock::CpuInterval>>,
    timed_intervals: BTreeMap<String, Vec<domain_bounds::TimedInterval>>,
    timed_exclusive_intervals: BTreeMap<String, Vec<domain_bounds::TimedInterval>>,
    interval_missing: bool,
    exclusive: u64,
    exclusive_threads: BTreeMap<String, u64>,
    cpu_stage: bool,
    cpu_valid: bool,
    cpu_missing: bool,
    coarse_threads: BTreeMap<String, u64>,
    coarse_exclusive: u64,
    coarse_valid: bool,
    coarse_missing: bool,
    active: u64,
}
struct State {
    calibration: clock::Calibration,
    io_wait: io_wait::Ledger,
    entries: Mutex<BTreeMap<&'static str, Entry>>,
    folded: Mutex<BTreeMap<(String, String), Vec<clock::CpuInterval>>>,
    wall_folded: Mutex<BTreeMap<String, u64>>,
    finished: AtomicBool,
    workers: AtomicUsize,
    bindings: AtomicUsize,
    dispatch: Mutex<Option<tracing::Dispatch>>,
}
struct Frame {
    name: &'static str,
    last_cpu: Option<u64>,
    last_coarse_cpu: Option<u64>,
    last_wall: Instant,
}
mod chrome;
mod io_wait;
pub use io_wait::{io_call, AnnotatedIoWait};
mod request;
mod setup;
pub use request::{RequestContext, RequestContextGuard};
mod context;
pub use context::{StageContext, StageContextGuard};
thread_local! {static STACK:RefCell<Vec<Frame>>=const {RefCell::new(Vec::new())};}

fn cpu_interval(start: Option<u64>, end: Option<u64>) -> Option<u64> {
    end.zip(start)
        .and_then(|(end, start)| end.checked_sub(start))
}
fn cpu_boundary(_state: &State) -> (Option<u64>, Option<u64>) {
    let sample = clock::thread_coarse_ns();
    (sample, sample)
}
fn outermost_name(stack: &[Frame], name: &str) -> bool {
    !stack.iter().any(|frame| frame.name == name)
}
fn coarse_segment(state: &State, now: Option<u64>) {
    STACK.with(|stack| {
        if let Some(frame) = stack.borrow_mut().last_mut() {
            let mut entries = state.entries.lock().unwrap_or_else(|e| e.into_inner());
            let entry = entries.entry(frame.name).or_default();
            match cpu_interval(frame.last_coarse_cpu, now) {
                Some(delta) => entry.coarse_exclusive += delta,
                None => entry.coarse_missing = true,
            }
            frame.last_coarse_cpu = now;
        }
    });
}
fn cpu_segment(state: &State, now: Option<u64>, coarse: Option<u64>, wall: Instant) {
    STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        let path = stack
            .iter()
            .map(|frame| frame.name)
            .collect::<Vec<_>>()
            .join(";");
        if let Some(frame) = stack.last_mut() {
            *state
                .wall_folded
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .entry(path.clone())
                .or_default() += wall
                .duration_since(frame.last_wall)
                .as_nanos()
                .min(u64::MAX as u128) as u64;
            let interval_start = frame.last_wall;
            frame.last_wall = wall;
            if let Some(delta) = cpu_interval(frame.last_cpu, now) {
                let thread = thread_label::owned();
                let mut entries = state.entries.lock().unwrap_or_else(|e| e.into_inner());
                entries.entry(frame.name).or_default().exclusive += delta;
                *entries
                    .entry(frame.name)
                    .or_default()
                    .exclusive_threads
                    .entry(thread.clone())
                    .or_default() += delta;
                if let Some(interval) = clock::CpuInterval::from_samples(
                    frame.last_cpu,
                    now,
                    frame.last_coarse_cpu,
                    coarse,
                ) {
                    entries
                        .entry(frame.name)
                        .or_default()
                        .exclusive_intervals
                        .entry(thread.clone())
                        .or_default()
                        .push(interval);
                    entries
                        .entry(frame.name)
                        .or_default()
                        .timed_exclusive_intervals
                        .entry(thread.clone())
                        .or_default()
                        .push(domain_bounds::TimedInterval {
                            cpu: interval,
                            begin: interval_start,
                            end: wall,
                        });
                    state
                        .folded
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .entry((thread, path))
                        .or_default()
                        .push(interval);
                } else {
                    entries.entry(frame.name).or_default().interval_missing = true;
                }
            } else {
                state
                    .entries
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .entry(frame.name)
                    .or_default()
                    .cpu_missing = true;
            }
            frame.last_cpu = now;
        }
    });
}
pub struct StageGuard {
    state: Option<Arc<State>>,
    name: &'static str,
    start: Instant,
    cpu: Option<u64>,
    coarse_cpu: Option<u64>,
    process: clock::ProcessIo,
    allocations: u64,
    bytes: u64,
    prior_peak: u64,
    aggregate_interval: bool,
    entered: Option<tracing::span::EnteredSpan>,
    thread_bound: PhantomData<Rc<()>>,
}
/// Enter the same named stage on every participating thread. Guards are thread-bound.
pub fn stage(name: &'static str) -> StageGuard {
    let state = request::active_state();
    if state.is_none() {
        return StageGuard {
            state: None,
            name,
            start: Instant::now(),
            cpu: None,
            coarse_cpu: None,
            process: clock::ProcessIo::default(),
            allocations: 0,
            bytes: 0,
            prior_peak: 0,
            aggregate_interval: true,
            entered: None,
            thread_bound: PhantomData,
        };
    }
    let (start_cpu, start_coarse_cpu) = state
        .as_ref()
        .map(|state| cpu_boundary(state))
        .unwrap_or((None, None));
    let start_wall = Instant::now();
    let aggregate_interval = STACK.with(|stack| outermost_name(stack.borrow().as_slice(), name));
    if let Some(state) = &state {
        cpu_segment(state, start_cpu, start_coarse_cpu, start_wall);
        coarse_segment(state, start_coarse_cpu);
        memory::enter(state, name);
        STACK.with(|stack| {
            stack.borrow_mut().push(Frame {
                name,
                last_cpu: start_cpu,
                last_coarse_cpu: start_coarse_cpu,
                last_wall: start_wall,
            })
        });
    }
    let (allocations, bytes, _) = allocator::snapshot();
    let prior_peak = allocator::reset_peak();
    StageGuard {
        cpu: start_cpu,
        coarse_cpu: start_coarse_cpu,
        state,
        name,
        start: start_wall,
        process: clock::process_io(),
        allocations,
        bytes,
        prior_peak,
        aggregate_interval,
        entered: Some(
            tracing::info_span!(
                "compiler_stage",
                stage = name,
                cpu_raw = tracing::field::Empty,
                cpu_raw_units = "thread_cpu_nanoseconds",
                allocated_bytes = tracing::field::Empty,
                allocations = tracing::field::Empty,
                peak_live_bytes = tracing::field::Empty
            )
            .entered(),
        ),
        thread_bound: PhantomData,
    }
}
/// Explicit byte counts and blocked duration belong to the active leaf stage.
/// This is partial coverage unless every I/O call in that stage is instrumented.
pub fn record_io(
    read_bytes: u64,
    write_bytes: u64,
    blocked: impl Into<Option<std::time::Duration>>,
) {
    let Some(state) = request::active_state() else {
        return;
    };
    STACK.with(|stack| {
        if let Some(frame) = stack.borrow().last() {
            let mut entries = state.entries.lock().unwrap_or_else(|e| e.into_inner());
            let report = &mut entries.entry(frame.name).or_default().report;
            report.attributed_read_bytes = report.attributed_read_bytes.saturating_add(read_bytes);
            report.attributed_write_bytes =
                report.attributed_write_bytes.saturating_add(write_bytes);
            if let Some(blocked) = blocked.into() {
                report.io_blocked_s =
                    Some(report.io_blocked_s.unwrap_or(0.0) + blocked.as_secs_f64());
            }
        }
    });
}
impl Drop for StageGuard {
    fn drop(&mut self) {
        let Some(state) = &self.state else {
            return;
        };
        let (end_cpu, end_coarse_cpu) = cpu_boundary(state);
        let end_wall = Instant::now();
        cpu_segment(state, end_cpu, end_coarse_cpu, end_wall);
        coarse_segment(state, end_coarse_cpu);
        let cpu = cpu_interval(self.cpu, end_cpu);
        let coarse_cpu = cpu_interval(self.coarse_cpu, end_coarse_cpu);
        STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            stack.pop();
            if let Some(parent) = stack.last_mut() {
                parent.last_cpu = end_cpu;
                parent.last_coarse_cpu = end_coarse_cpu;
                parent.last_wall = end_wall;
            }
        });
        let (allocations, bytes, _) = allocator::snapshot();
        let peak = allocator::restore_peak(self.prior_peak);
        let process = clock::process_io();
        let mut entries = state.entries.lock().unwrap_or_else(|e| e.into_inner());
        let entry = entries.entry(self.name).or_default();
        entry.cpu_stage = true;
        entry.active = entry.active.saturating_sub(1);
        entry.report.name = self.name.into();
        entry.report.calls += 1;
        thread_label::with_label(|thread| {
            record_cpu_interval(entry, thread, cpu, self.aggregate_interval);
            if self.aggregate_interval {
                if let Some(interval) = clock::CpuInterval::from_samples(
                    self.cpu,
                    end_cpu,
                    self.coarse_cpu,
                    end_coarse_cpu,
                ) {
                    entry
                        .intervals
                        .entry(thread.to_owned())
                        .or_default()
                        .push(interval);
                    entry
                        .timed_intervals
                        .entry(thread.to_owned())
                        .or_default()
                        .push(domain_bounds::TimedInterval {
                            cpu: interval,
                            begin: self.start,
                            end: end_wall,
                        });
                } else {
                    entry.interval_missing = true;
                }
            }
            record_coarse_interval(entry, thread, coarse_cpu, self.aggregate_interval);
        });
        if self.aggregate_interval {
            entry.report.wall_s += end_wall.duration_since(self.start).as_secs_f64();
            entry.report.allocations += allocations.saturating_sub(self.allocations);
            entry.report.allocated_bytes += bytes.saturating_sub(self.bytes);
        }
        entry.report.peak_live_bytes = entry.report.peak_live_bytes.max(peak);
        let add = |target: &mut Option<u64>, end: Option<u64>, begin: Option<u64>| {
            if let Some(bytes) = end.zip(begin).map(|(a, b)| a.saturating_sub(b)) {
                *target = Some(target.unwrap_or(0) + bytes);
            }
        };
        add(
            &mut entry.report.read_bytes,
            process.read_bytes,
            self.process.read_bytes,
        );
        add(
            &mut entry.report.write_bytes,
            process.write_bytes,
            self.process.write_bytes,
        );
        entry.report.io_scope = "overlapping_process_windows_not_additive";
        if let Some(entered) = self.entered.take() {
            if let Some(cpu) = cpu {
                entered.record("cpu_raw", cpu);
            }
            entered.record("allocated_bytes", bytes.saturating_sub(self.bytes));
            entered.record("allocations", allocations.saturating_sub(self.allocations));
            entered.record("peak_live_bytes", peak);
        }
    }
}

/// Same-named nested spans on one thread cover a union, not two independent
/// intervals. Their Chrome spans remain separate, but the stage aggregate uses
/// only the outermost interval. Missing nested clocks still invalidate coverage.
fn record_cpu_interval(entry: &mut Entry, thread: &str, cpu: Option<u64>, aggregate: bool) {
    if let Some(cpu) = cpu {
        if aggregate {
            *entry.threads.entry(thread.into()).or_default() += cpu;
            entry.cpu_valid = true;
        }
    } else {
        entry.cpu_missing = true;
    }
}
fn record_coarse_interval(entry: &mut Entry, thread: &str, cpu: Option<u64>, aggregate: bool) {
    match cpu {
        Some(cpu) if aggregate => {
            *entry.coarse_threads.entry(thread.into()).or_default() += cpu;
            entry.coarse_valid = true;
        }
        None => entry.coarse_missing = true,
        _ => (),
    }
}

pub struct ProfileGuard {
    state: Arc<State>,
    start: Instant,
    process: clock::Process,
    path: PathBuf,
    chrome: Option<chrome::FlushGuard>,
    flame: Option<tracing_flame::FlushGuard<std::io::BufWriter<trace_output::TraceWriter>>>,
    trace_outputs: trace_output::Outputs,
    memory_sampler: Option<memory::Sampler>,
    request_binding: Option<RequestContextGuard>,
    request_lease: request::RequestLease,
}
pub fn artifact_path(path: &Path, suffix: &str) -> PathBuf {
    path.with_extension(suffix.trim_start_matches('.'))
}
pub fn initialize(path: &Path) -> Result<ProfileGuard, String> {
    setup::initialize(path)
}

impl ProfileGuard {
    /// Captures this exact request for scoped work; finished tokens refuse entry.
    pub fn request_context(&self) -> RequestContext {
        RequestContext::from_state(&self.state).expect("live profiler dispatch")
    }

    /// Lets a caller select a proven alternate pipeline (for example an
    /// authenticated unchanged build). Missing selected stages still fail the
    /// critical-path measurement in `finish`.
    pub fn has_stage(&self, name: &str) -> bool {
        self.state
            .entries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(name)
            .is_some_and(|entry| entry.report.calls > 0)
    }
    /// Supply sequential inclusive names plus `exclusive:name` residual parents.
    /// Residuals exclude nested CPU stages; the caller must cover omitted children
    /// and prove that selected inclusive stages do not overlap.
    pub fn finish(mut self, sequential_stages: &[&str]) -> Result<Report, String> {
        let result = self.finish_inner(sequential_stages, &[]);
        if result.is_ok() {
            self.close_request();
        }
        result
    }
    /// Add opt-in domain proofs without changing critical-path or process-audit metrics.
    pub fn finish_with_domains(
        mut self,
        sequential_stages: &[&str],
        domains: &[CpuDomain<'_>],
    ) -> Result<Report, String> {
        let result = self.finish_inner(sequential_stages, domains);
        if result.is_ok() {
            self.close_request();
        }
        result
    }
    fn close_request(&mut self) {
        self.request_binding.take();
        self.request_lease.close();
    }
    fn finish_inner(
        &mut self,
        sequential_stages: &[&str],
        domains: &[CpuDomain<'_>],
    ) -> Result<Report, String> {
        self.request_lease.begin_close();
        if self
            .state
            .bindings
            .load(std::sync::atomic::Ordering::Acquire)
            > 1
            || self
                .state
                .workers
                .load(std::sync::atomic::Ordering::Acquire)
                != 0
            || self
                .state
                .entries
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .values()
                .any(|e| e.active != 0)
        {
            return Err(
                "profile finish requires all stage guards and worker lifetimes joined".into(),
            );
        }
        let shutdown = internal_observer::InternalThreadObserver::new(
            Arc::clone(&self.state),
            "profile.finalization",
        );
        if let Some(sampler) = self.memory_sampler.take() {
            sampler.stop()?;
        }
        // Finish drains the bounded queue and joins the Chrome writer. Its
        // direct lifetime CPU receipt must exist before the report snapshot.
        let chrome_result = self
            .chrome
            .take()
            .map(chrome::FlushGuard::finish)
            .transpose();
        let flame_result = self.flame.as_ref().map(|guard| guard.flush()).transpose();
        self.flame.take();
        let trace_output = self
            .trace_outputs
            .finish()
            .map_err(|error| error.to_string())?;
        chrome_result?;
        flame_result.map_err(|error| error.to_string())?;
        drop(shutdown);
        let process = clock::process();
        let measured_wall = self.start.elapsed().as_secs_f64();
        let delta = |a: Option<u64>, b: Option<u64>| a.zip(b).map(|(a, b)| a.saturating_sub(b));
        let total = delta(process.cpu_ns, self.process.cpu_ns).map(|v| v as f64 / 1e9);
        let thread_calibrations: Vec<clock::ThreadCalibration> = Vec::new();
        // Only failed/backward direct stage clock samples can omit CPU data.
        let omitted_threads = self
            .state
            .folded
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|((_thread, _), intervals)| {
                intervals
                    .iter()
                    .any(|interval| clock::convert_interval(*interval).is_none())
            })
            .map(|((thread, _), _)| thread.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let entries = self.state.entries.lock().unwrap_or_else(|e| e.into_inner());
        let stages = entries
            .values()
            .map(|entry| {
                let mut report = entry.report.clone();
                report.cpu_measurement = if report.name == "compiler.worker_lifetime" {
                    "worker_lifetime_coverage_not_additive_stage_cpu"
                } else if entry.cpu_stage {
                    "stage_thread_cpu"
                } else {
                    "wall_allocations_only"
                };
                report.wall_scope = "sum_thread_intervals_not_phase_elapsed";
                report.allocation_scope =
                    "sum_thread_local_inclusive_interval_deltas_not_process_total";
                report.peak_live_scope =
                    "process_requested_live_bytes_observed_on_stage_thread_allocations";
                if matches!(
                    report.name.as_str(),
                    "profile.setup"
                        | "profile.finalization"
                        | "profile.chrome_writer"
                        | "profiler.memory_sampler"
                        | "compiler.worker_lifetime"
                ) {
                    report.allocation_scope = "unmeasured_internal_observer";
                    report.peak_live_scope = "unmeasured_internal_observer";
                }
                report.sampled_private_scope =
                    "process_current_private_bytes_sampled_while_stage_active_not_attributable";
                if entry.cpu_valid && !entry.cpu_missing && !entry.interval_missing {
                    let converted = entry
                        .intervals
                        .values()
                        .map(|intervals| {
                            intervals
                                .iter()
                                .map(|interval| clock::convert_interval(*interval))
                                .sum::<Option<f64>>()
                        })
                        .collect::<Option<Vec<_>>>();
                    if let Some(converted) = converted {
                        report.cpu_s = Some(converted.iter().sum());
                        report.max_thread_cpu_s = converted.into_iter().reduce(f64::max);
                    }
                    report.exclusive_cpu_s = entry
                        .exclusive_intervals
                        .values()
                        .map(|intervals| {
                            intervals
                                .iter()
                                .map(|interval| clock::convert_interval(*interval))
                                .sum::<Option<f64>>()
                        })
                        .sum::<Option<f64>>();
                    report.max_thread_exclusive_cpu_s = entry
                        .exclusive_intervals
                        .values()
                        .map(|intervals| {
                            intervals
                                .iter()
                                .map(|v| clock::convert_interval(*v))
                                .sum::<Option<f64>>()
                        })
                        .collect::<Option<Vec<_>>>()
                        .and_then(|values| values.into_iter().reduce(f64::max));
                    let bounds = entry
                        .intervals
                        .values()
                        .map(|intervals| interval_bounds(intervals))
                        .collect::<Vec<_>>();
                    report.cpu_bounds_s = Some(sum_bounds(bounds.iter().copied()));
                    report.max_thread_cpu_bounds_s =
                        bounds.into_iter().reduce(|a, b| clock::CpuBounds {
                            lower: a.lower.max(b.lower),
                            upper: a.upper.max(b.upper),
                        });
                    report.exclusive_cpu_bounds_s = Some(sum_bounds(
                        entry
                            .exclusive_intervals
                            .values()
                            .map(|intervals| interval_bounds(intervals)),
                    ));
                    report.max_thread_exclusive_cpu_bounds_s = entry
                        .exclusive_intervals
                        .values()
                        .map(|intervals| interval_bounds(intervals))
                        .reduce(|a, b| clock::CpuBounds {
                            lower: a.lower.max(b.lower),
                            upper: a.upper.max(b.upper),
                        });
                }
                if entry.coarse_valid && !entry.coarse_missing {
                    report.coarse_thread_cpu_s =
                        Some(entry.coarse_threads.values().sum::<u64>() as f64 / 1e9);
                    report.coarse_max_thread_cpu_s =
                        entry.coarse_threads.values().max().map(|v| *v as f64 / 1e9);
                    report.coarse_exclusive_thread_cpu_s =
                        Some(entry.coarse_exclusive as f64 / 1e9);
                }
                report
            })
            .collect::<Vec<_>>();
        let covered_union = if entries
            .values()
            .filter(|entry| entry.cpu_stage)
            .any(|entry| !entry.cpu_valid || entry.cpu_missing || entry.interval_missing)
        {
            None
        } else {
            let mut by_thread: BTreeMap<String, Vec<clock::CpuInterval>> = BTreeMap::new();
            for entry in entries.values() {
                for (thread, intervals) in &entry.intervals {
                    by_thread
                        .entry(thread.clone())
                        .or_default()
                        .extend(intervals.iter().copied());
                }
            }
            by_thread
                .into_values()
                .map(|intervals| {
                    let cpu = worker::union_interval_cpu(intervals.clone());
                    union_interval_bounds(intervals).map(|bounds| (cpu, bounds))
                })
                .collect::<Option<Vec<_>>>()
                .map(|values| {
                    let cpu = values.iter().map(|(cpu, _)| *cpu).sum::<u64>() as f64 / 1e9;
                    let bounds = sum_bounds(values.into_iter().map(|(_, bounds)| bounds));
                    (cpu, bounds)
                })
        };
        let covered_bounds = covered_union.map(|(_, bounds)| bounds);
        let covered = covered_union.map(|(cpu, _)| cpu);
        let domain_cpu_bounds = domain_bounds::collect(domains, &entries, &stages);
        drop(entries);
        // The direct stage and coarse endpoints are the same clock. Preserve
        // the legacy field with the same union, rather than double-counting.
        let coarse_covered = covered;
        let unique = sequential_stages
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        let critical = if sequential_stages.is_empty() || unique.len() != sequential_stages.len() {
            None
        } else {
            sequential_stages
                .iter()
                .map(|name| {
                    let (stage, exclusive) = critical_stage(&stages, name)?;
                    if exclusive {
                        stage.max_thread_exclusive_cpu_s
                    } else {
                        stage.max_thread_cpu_s
                    }
                })
                .sum::<Option<f64>>()
        };
        let critical_bounds =
            if sequential_stages.is_empty() || unique.len() != sequential_stages.len() {
                None
            } else {
                sequential_stages
                    .iter()
                    .map(|name| {
                        let (stage, exclusive) = critical_stage(&stages, name)?;
                        if exclusive {
                            stage.max_thread_exclusive_cpu_bounds_s
                        } else {
                            stage.max_thread_cpu_bounds_s
                        }
                    })
                    .collect::<Option<Vec<_>>>()
                    .map(|values| sum_bounds(values.into_iter()))
            };
        let report = Report {
            annotated_io_wait: self.state.io_wait.report(),
            domain_cpu_bounds,
            domain_cpu_selectors: stage_domains::selectors(domains),
            trace_output,
            schema: 1,
            wall_s: measured_wall,
            wall_scope: "profile_elapsed_wall_interval",
            critical_path_cpu_s: critical,
            critical_path_stages: sequential_stages.iter().map(|name| (*name).to_string()).collect(),
            total_cpu_s: total,
            covered_thread_cpu_s: covered,
            critical_path_cpu_bounds_s: critical_bounds,
            covered_thread_cpu_bounds_s: covered_bounds,
            cpu_crosscheck_ratio_bounds: total.filter(|v| *v > 0.0).zip(covered_bounds).map(|(total, bounds)| clock::CpuBounds { lower: bounds.lower / total, upper: bounds.upper / total }),
            cpu_bounds_method: "paired_thread_cpu_quantization",
            covered_cpu_bounds_method: "participating_thread_interval_union",
            cpu_bounds_quantum_s: if cfg!(windows) { 0.03125 } else { 0.0 },
            peak_private_bytes: process.peak_private_bytes,
            peak_private_scope: "process_lifetime_os_private_peak",
            peak_allocator_live_bytes: allocator::peak(),
            peak_allocator_live_scope: "process_lifetime_requested_live_allocation_peak",
            read_bytes: delta(process.read_bytes, self.process.read_bytes),
            write_bytes: delta(process.write_bytes, self.process.write_bytes),
            allocation_counting: cfg!(feature = "allocation-counting"),
            calibration: self.state.calibration.clone(),
            cpu_crosscheck_ratio: covered.zip(total.filter(|v| *v > 0.0)).map(|(covered, total)| covered / total),
            cpu_precision_scope: if cfg!(windows) {
                "direct_GetThreadTimes_stage_boundaries_with_quantization_bounds"
            } else {
                "native_thread_cpu_clock_platform_resolution"
            },
            coarse_covered_thread_cpu_s: coarse_covered,
            coarse_cpu_crosscheck_ratio: coarse_covered.zip(total.filter(|v| *v > 0.0)).map(|(covered, total)| covered / total),
            thread_calibrations: thread_calibrations.clone(),
            cpu_conversion_complete: covered.is_some() && critical.is_some() && omitted_threads.is_empty(),
            cpu_folded_omitted_threads: omitted_threads,
            stages,
            coverage_notes: vec![
                "Profiler setup/finalization and memory-worker CPU use direct non-tracing endpoint receipts. Chrome writer CPU covers its first underlying write/flush through drop after final flush; the bounded request-local Chrome writer buffers its initial output, so worker startup/initial buffered serialization before that boundary is unobserved. Worker joins precede the independent process endpoint and report snapshot. These internal receipts record CPU/wall only; allocation fields are not separately observed. Report serialization after the snapshot is outside this measurement window.".into(),
                "Stage CPU uses GetThreadTimes on Windows or CLOCK_THREAD_CPUTIME_ID on Linux, directly as nanoseconds; no cycles or calibration. Item-only spans record wall and allocations and do not split parent CPU intervals. Successful monotonic Windows stage endpoints provide bounds plus/minus31.25ms. Missing clocks stay unknown. Independent process coverage and entire ratio bounds retain5% tolerance. Chrome cpu_raw units are thread CPU nanoseconds.".into(),
                "CPU folded stacks use exclusive entered stage segments; uninstrumented threads/work are excluded. Chrome/flame wall traces come from tracing spans.".into(),
                "Same-named nested spans on one thread contribute only their outermost inclusive CPU, wall and allocation interval to the named stage aggregate; call counts and individual Chrome spans retain every call.".into(),
                "Allocator numbers include profiler overhead and nested scopes; peak_live is observed process allocator live bytes on current-thread allocations, not OS private memory attribution. Allocation counting requires the executable to install CountingAllocator.".into(),
                "Windows stage private memory is current process PrivateUsage sampled nominally every 20 ms while named stages are active. Values overlap across stages, include profiler overhead, miss short stages and between-sample peaks, and are not allocations attributable to a stage. Null means no successful sample; failed samples are counted. Other platforms have no stage private-memory sampling.".into(),
                "Stage I/O uses process-wide overlapping windows and includes profiling writes; it is not additive. Explicit attributed bytes/call elapsed/block durations cover only annotated operations; call elapsed includes scheduling and copying and is not blocked I/O. Failed calls can leave partial byte counts unknown. Windows peak_private is process lifetime peak committed private/pagefile usage; Linux private peak unavailable.".into(),
            ],
            private_memory_sample_interval_ms: memory::interval_ms(),
        };
        let mut file =
            File::create(artifact_path(&self.path, ".cpu.folded")).map_err(|e| e.to_string())?;
        let mut converted_stacks = BTreeMap::<String, f64>::new();
        for ((_thread, stack), intervals) in self
            .state
            .folded
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
        {
            if let Some(seconds) = intervals
                .iter()
                .map(|interval| clock::convert_interval(*interval))
                .sum::<Option<f64>>()
            {
                *converted_stacks.entry(stack.clone()).or_default() += seconds;
            }
        }
        for (stack, seconds) in converted_stacks {
            let ns = (seconds * 1e9).round() as u64;
            if ns > 0 {
                writeln!(file, "{stack} {ns}").map_err(|e| e.to_string())?;
            }
        }
        drop(file);
        let mut wall =
            File::create(artifact_path(&self.path, ".wall.folded")).map_err(|e| e.to_string())?;
        for (stack, ns) in self
            .state
            .wall_folded
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
        {
            if *ns > 0 {
                writeln!(wall, "{stack} {ns}").map_err(|e| e.to_string())?;
            }
        }
        drop(wall);
        for kind in ["cpu", "wall"] {
            let folded_path = artifact_path(&self.path, &format!(".{kind}.folded"));
            if std::fs::metadata(&folded_path)
                .map_err(|e| e.to_string())?
                .len()
                == 0
            {
                std::fs::write(artifact_path(&self.path,&format!(".{kind}.svg")),format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"600\" height=\"60\"><text x=\"10\" y=\"30\">No measured {kind} spans available</text></svg>")).map_err(|e|e.to_string())?;
                continue;
            }
            let mut options = inferno::flamegraph::Options::default();
            options.title = format!("Compiler {kind} span profile");
            inferno::flamegraph::from_reader(
                &mut options,
                BufReader::new(
                    File::open(artifact_path(&self.path, &format!(".{kind}.folded")))
                        .map_err(|e| e.to_string())?,
                ),
                File::create(artifact_path(&self.path, &format!(".{kind}.svg")))
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        serde_json::to_writer_pretty(
            File::create(artifact_path(&self.path, ".report.json")).map_err(|e| e.to_string())?,
            &report,
        )
        .map_err(|e| e.to_string())?;
        Ok(report)
    }
}
impl Drop for ProfileGuard {
    fn drop(&mut self) {
        if self.chrome.is_some() {
            if let Err(error) = self.finish_inner(&[], &[]) {
                eprintln!("profile artifact write failed: {error}");
            }
        }
        if self.memory_sampler.is_some() || self.chrome.is_some() || self.flame.is_some() {
            if let Some(sampler) = self.memory_sampler.take() {
                let _ = sampler.stop();
            }
            self.chrome.take();
            self.flame.take();
            let _ = self.trace_outputs.finish();
        }
        self.close_request();
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod interval_tests;
mod allocator_maintenance;
pub use allocator_maintenance::{allocator_commit_bytes, print_allocator_stats, reclaim_unused_allocator_pages};

/// Scoped wall timer for stage internals, printed to the process stderr when
/// `DMB_TIMINGS_DETAIL=1`. It is a diagnostic only and has no effect otherwise.
pub struct DetailTimer {
    label: &'static str,
    started: Option<Instant>,
}
static DETAIL_WRITER: std::sync::OnceLock<fn(std::fmt::Arguments<'_>)> = std::sync::OnceLock::new();
/// Where `DMB_TIMINGS_DETAIL=1` lines go (default: this process's stderr). The compiler daemon sends them to the request's
/// client, whose build output is the only place a daemon request's timeline can be read.
pub fn set_detail_writer(writer: fn(std::fmt::Arguments<'_>)) {
    let _ = DETAIL_WRITER.set(writer);
}
fn detail_line(line: std::fmt::Arguments<'_>) {
    match DETAIL_WRITER.get() {
        Some(writer) => writer(line),
        None => eprintln!("{line}"),
    }
}
/// One diagnostic line, to the same place as the detail timers (the request's client when the daemon serves it).
pub fn detail_note(line: std::fmt::Arguments<'_>) {
    if detail_enabled() {
        detail_line(line);
    }
}
/// Starts a [`DetailTimer`]; free when detail timings are disabled.
pub fn detail_timer(label: &'static str) -> DetailTimer {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let enabled = *ENABLED.get_or_init(|| std::env::var_os("DMB_TIMINGS_DETAIL").is_some_and(|v| v == "1"));
    DetailTimer {
        label,
        started: enabled.then(Instant::now),
    }
}
/// Timers that finish within this many seconds are summed per label and printed once per request by [`detail_summary`]; a longer
/// one is printed when it ends. Printing every call from a worker made `DMB_TIMINGS_DETAIL=1` slow the thing it measured (one
/// stderr line per file, under the input capture lock: about 1.5 s of a 5 s edit).
const DETAIL_PRINT_ABOVE_SECS: f64 = 0.05;
static DETAIL_SUMS: Mutex<Vec<(&'static str, u64, u64)>> = Mutex::new(Vec::new());
impl Drop for DetailTimer {
    fn drop(&mut self) {
        if let Some(started) = self.started {
            let elapsed = started.elapsed();
            if elapsed.as_secs_f64() > DETAIL_PRINT_ABOVE_SECS {
                detail_line(format_args!("detail {}: {:.3}s", self.label, elapsed.as_secs_f64()));
                return;
            }
            let mut sums = DETAIL_SUMS.lock().unwrap_or_else(|e| e.into_inner());
            match sums.iter_mut().find(|(label, _, _)| std::ptr::eq(*label, self.label) || *label == self.label) {
                Some(entry) => {
                    entry.1 += elapsed.as_nanos() as u64;
                    entry.2 += 1;
                }
                None => sums.push((self.label, elapsed.as_nanos() as u64, 1)),
            }
        }
    }
}
/// Prints (and clears) the per-label totals of the detail timers that finished quickly, largest first: one block per request.
pub fn detail_summary() {
    let mut sums = std::mem::take(&mut *DETAIL_SUMS.lock().unwrap_or_else(|e| e.into_inner()));
    if sums.is_empty() {
        return;
    }
    sums.sort_by(|a, b| b.1.cmp(&a.1));
    detail_line(format_args!("detail summary (timers of at most {DETAIL_PRINT_ABOVE_SECS} s, summed over threads):"));
    for (label, nanos, calls) in sums {
        detail_line(format_args!("detail   {label}: {:.3}s over {calls} calls", nanos as f64 / 1e9));
    }
}

/// Prints `detail mark <label>: <seconds since start>` when
/// `DMB_TIMINGS_DETAIL=1`; consecutive marks attribute a request's wall time.
pub fn detail_mark(label: &'static str, start: Instant) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ENABLED.get_or_init(|| std::env::var_os("DMB_TIMINGS_DETAIL").is_some_and(|v| v == "1")) {
        detail_line(format_args!("detail mark {label}: {:.3}s", start.elapsed().as_secs_f64()));
        request_mark(label);
    }
}

/// When the request timeline started, and the process's CPU nanoseconds then (`None` where the platform query fails).
// Each daemon request owns a dedicated serving thread and response stream.
// Concurrent builds must not reset another request's elapsed-time origin.
// The CPU sample remains process-wide and includes concurrent work.
thread_local! {
    static REQUEST_ORIGIN: std::cell::Cell<Option<(Instant, Option<u64>)>> = const { std::cell::Cell::new(None) };
}
fn request_origin_now() -> (Instant, Option<u64>) {
    (Instant::now(), clock::process().cpu_ns)
}
pub fn detail_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("DMB_TIMINGS_DETAIL").is_some_and(|v| v == "1"))
}
/// Starts the request timeline used by [`request_mark`] (`DMB_TIMINGS_DETAIL=1`).
/// The daemon calls it when a build request arrives, so the timeline covers
/// admission, the build and the reply; one-shot builds start it in the runner.
pub fn request_marks_begin() {
    if detail_enabled() {
        REQUEST_ORIGIN.set(Some(request_origin_now()));
    }
}
/// Starts the request timeline only when none is running.
pub fn request_marks_begin_if_idle() {
    if detail_enabled() {
        if REQUEST_ORIGIN.get().is_none() {
            REQUEST_ORIGIN.set(Some(request_origin_now()));
        }
    }
}
/// Ends the request timeline after printing a final mark.
pub fn request_marks_end(label: &'static str) {
    if detail_enabled() {
        detail_summary();
        request_mark(label);
        REQUEST_ORIGIN.set(None);
    }
}
/// Prints `detail rmark <label>: <seconds since request arrival>s cpu=<process CPU seconds since then>s` when
/// `DMB_TIMINGS_DETAIL=1`. Consecutive marks attribute the whole request wall, and the CPU of every thread of the
/// process between them (`tools/dmb/scripts/incremental_bench/stages.py` reads both). The CPU part is left out where
/// the platform query fails.
pub fn request_mark(label: &'static str) {
    memory_mark(label);
    if detail_enabled() {
        if let Some((origin, cpu_origin)) = REQUEST_ORIGIN.get() {
            let wall = origin.elapsed().as_secs_f64();
            match (cpu_origin, clock::process().cpu_ns) {
                (Some(start), Some(now)) => detail_line(format_args!(
                    "detail rmark {label}: {wall:.3}s cpu={:.3}s",
                    now.saturating_sub(start) as f64 / 1e9
                )),
                _ => detail_line(format_args!("detail rmark {label}: {wall:.3}s")),
            }
        }
    }
}

/// Diagnostic memory accounting at every request mark (`DMB_MEM_MARKS=1`, needs the `allocation-counting` feature for
/// the live figure): prints `mem mark <label>: live=<MB> peak=<MB> commit=<MB>`. With the `allocation-sites` feature and
/// `DMB_ALLOC_SITES_PATH`, the marks named in `DMB_ALLOC_SITES_MARKS` (comma separated, `*` for all) also append the
/// live-bytes-by-call-site report, so one cold compile can be broken down by stage without a daemon.
fn memory_mark(label: &'static str) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("DMB_MEM_MARKS").is_some_and(|v| v == "1")) {
        return;
    }
    #[cfg(feature = "allocation-counting")]
    let (live, peak) = (
        allocator::CountingAllocator::live_requested_bytes() / 1_000_000,
        allocator::peak() / 1_000_000,
    );
    #[cfg(not(feature = "allocation-counting"))]
    let (live, peak) = (0u64, 0u64);
    let commit = allocator_commit_bytes().unwrap_or(0) / 1_000_000;
    #[cfg(windows)]
    let private = clock::current_private_bytes().unwrap_or(0) / 1_000_000;
    #[cfg(not(windows))]
    let private = 0u64;
    eprintln!("mem mark {label}: live={live}MB peak={peak}MB commit={commit}MB private={private}MB");
    #[cfg(feature = "allocation-sites")]
    if let (Some(path), Ok(marks)) = (
        std::env::var_os("DMB_ALLOC_SITES_PATH").filter(|path| !path.is_empty()),
        std::env::var("DMB_ALLOC_SITES_MARKS"),
    ) {
        if marks == "*" || marks.split(',').any(|mark| mark == label) {
            use std::io::Write;
            let text = format!(
                "######## mark.{label} live={live}MB commit={commit}MB\n{}",
                allocation_sites::report(3000)
            );
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = file.write_all(text.as_bytes());
            }
        }
    }
}

/// Summed CPU time across worker threads for one named slot, reported per
/// request by [`take_accumulated`] when `DMB_TIMINGS_DETAIL=1`. Free otherwise.
pub struct Accumulator {
    pub label: &'static str,
    nanos: std::sync::atomic::AtomicU64,
    calls: std::sync::atomic::AtomicU64,
    registered: std::sync::atomic::AtomicBool,
}
impl Accumulator {
    pub const fn new(label: &'static str) -> Self {
        Self {
            label,
            nanos: std::sync::atomic::AtomicU64::new(0),
            calls: std::sync::atomic::AtomicU64::new(0),
            registered: std::sync::atomic::AtomicBool::new(false),
        }
    }
    /// Start timing; the guard adds its elapsed time when dropped.
    pub fn time(&'static self) -> AccumulatorGuard {
        AccumulatorGuard {
            slot: self,
            started: detail_enabled().then(Instant::now),
        }
    }
}
pub struct AccumulatorGuard {
    slot: &'static Accumulator,
    started: Option<Instant>,
}
impl Drop for AccumulatorGuard {
    fn drop(&mut self) {
        if let Some(started) = self.started {
            use std::sync::atomic::Ordering::Relaxed;
            self.slot.nanos.fetch_add(started.elapsed().as_nanos() as u64, Relaxed);
            self.slot.calls.fetch_add(1, Relaxed);
            if !self.slot.registered.swap(true, Relaxed) {
                ACCUMULATORS
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(self.slot);
            }
        }
    }
}
static ACCUMULATORS: std::sync::Mutex<Vec<&'static Accumulator>> = std::sync::Mutex::new(Vec::new());
/// `label=<cpu seconds>/<calls>` for every slot used since the last call; resets them.
pub fn take_accumulated() -> String {
    use std::sync::atomic::Ordering::Relaxed;
    let registry = ACCUMULATORS.lock().unwrap_or_else(|e| e.into_inner());
    registry
        .iter()
        .map(|slot| {
            format!(
                "{}={:.3}s/{}",
                slot.label,
                slot.nanos.swap(0, Relaxed) as f64 / 1e9,
                slot.calls.swap(0, Relaxed)
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod request_timeline_tests {
    use super::*;

    #[test]
    fn concurrent_request_end_preserves_its_sibling() {
        let original = REQUEST_ORIGIN.replace(Some(request_origin_now()));
        let here = REQUEST_ORIGIN.get();
        std::thread::spawn(|| {
            assert!(REQUEST_ORIGIN.get().is_none());
            REQUEST_ORIGIN.set(Some(request_origin_now()));
            REQUEST_ORIGIN.set(None);
        }).join().unwrap();
        assert_eq!(REQUEST_ORIGIN.replace(original), here);
    }
}
