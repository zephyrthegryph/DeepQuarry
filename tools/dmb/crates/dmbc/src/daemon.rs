//! Local daemon over the same request runner; transport owns no compiler pipeline.
use std::{
    io,
    sync::{Arc, Mutex},
    time::Duration,
};
mod analysis;
mod analysis_db;
mod analysis_model;
/// dq-analyze's parse provider (`DQ_ANALYZE_PARSE=dmbc`): in the daemon, the remembered model when its inputs are unchanged
/// (`analysis_model`); elsewhere a cold `analysis_tree::parse_for_analysis`.
pub(crate) fn analysis_provider(dme: &std::path::Path, checker: bool) -> Result<dq_analyze::sem::model_store::Parsed, String> {
    if service::hosting() {
        analysis_model::parse(dme, checker)
    } else {
        crate::analysis_tree::parse_for_analysis(dme, checker)
    }
}
/// The `analysis_results` owner line for the shared store report (none before the first hosted analysis request).
pub(crate) fn analysis_results_report() -> Option<String> {
    analysis::report_line()
}
pub use analysis::client as analyze_client;
mod build_admission;
mod crash_trace;
pub mod control;
mod cache_gc;
/// One cache pass with the configured size and age caps (`dmbc --cache-gc`).
pub fn cache_gc_once() -> String {
    cache_gc::run_configured()
}
pub mod endpoint_descriptor;
mod generation_listeners;
mod lifecycle_deadline;
mod protocol;
pub mod query;
pub mod resident;
mod service;
pub(crate) use service::{hosted_changes_since, hosted_frontend, hosting};
mod transport;

type OutputSink = Box<dyn Fn(bool, &[u8]) -> io::Result<()>>;
thread_local! {static OUTPUT:std::cell::RefCell<Option<OutputSink>>=const{std::cell::RefCell::new(None)};}
#[macro_export]
macro_rules! daemon_println {
    () => { $crate::daemon::emit_stdout(format_args!("")) };
    ($($argument:tt)*) => { $crate::daemon::emit_stdout(format_args!($($argument)*)) };
}
#[macro_export]
macro_rules! daemon_eprintln {
    () => { $crate::daemon::emit_stderr(format_args!("")) };
    ($($argument:tt)*) => { $crate::daemon::emit_stderr(format_args!($($argument)*)) };
}
pub fn emit_stderr(args: std::fmt::Arguments<'_>) {
    emit(false, args)
}
pub fn emit_stdout(args: std::fmt::Arguments<'_>) {
    emit(true, args)
}
fn emit(stdout: bool, args: std::fmt::Arguments<'_>) {
    use std::io::Write;
    let mut writer = OutputWriter { stdout };
    let result = writer.write_fmt(args).and_then(|()| writer.write_all(b"\n"));
    // A request's client that went away is not a compiler fault: its sink has already cancelled the request and noted it in the
    // daemon log, and the build stops at its next checkpoint with the retained session intact. Panicking here reset the host.
    // Without a request sink (a local compile) a failed stdout or stderr still stops the process.
    if let Err(error) = result {
        if !OUTPUT.with(|sink| sink.borrow().is_some()) {
            panic!("compiler diagnostic stream write failed: {error}");
        }
    }
}
/// Streaming adapters preserve arbitrary bytes and partial JSON-lines writes.
pub struct OutputWriter {
    stdout: bool,
}
pub fn stdout_writer() -> OutputWriter {
    OutputWriter { stdout: true }
}
pub fn stderr_writer() -> OutputWriter {
    OutputWriter { stdout: false }
}
impl io::Write for OutputWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        OUTPUT.with(|sink| {
            if let Some(sink) = sink.borrow().as_ref() {
                for chunk in bytes.chunks(65536) {
                    sink(self.stdout, chunk)?;
                }
                Ok(bytes.len())
            } else if self.stdout {
                io::Write::write(&mut io::stdout().lock(), bytes)
            } else {
                io::Write::write(&mut io::stderr().lock(), bytes)
            }
        })
    }
    fn flush(&mut self) -> io::Result<()> {
        OUTPUT.with(|sink| {
            if sink.borrow().is_some() {
                Ok(())
            } else if self.stdout {
                io::Write::flush(&mut io::stdout().lock())
            } else {
                io::Write::flush(&mut io::stderr().lock())
            }
        })
    }
}
struct OutputBinding;
impl Drop for OutputBinding {
    fn drop(&mut self) {
        OUTPUT.with(|sink| *sink.borrow_mut() = None);
    }
}
/// Bind this request thread's output to its client. The first failed write means the client went away (a killed `dmbc`, a run
/// cap, Ctrl-C): the request's `token` is cancelled so the build stops at its next checkpoint and releases its project lock, worker
/// permit and memory claim, and every later line is dropped instead of being retried against the dead pipe.
fn output_binding(stream: Arc<Mutex<transport::Stream>>, token: control::Cancellation) -> OutputBinding {
    let gone = std::sync::atomic::AtomicBool::new(false);
    OUTPUT.with(|sink| {
        *sink.borrow_mut() = Some(Box::new(move |stdout, bytes| {
            if gone.load(std::sync::atomic::Ordering::Acquire) {
                return Ok(());
            }
            let result = protocol::send(
                &mut *stream.lock().unwrap_or_else(|e| e.into_inner()),
                &protocol::Reply::Diagnostic {
                    stdout,
                    bytes: bytes.to_vec(),
                },
            );
            if let Err(error) = &result {
                gone.store(true, std::sync::atomic::Ordering::Release);
                token.cancel();
                eprintln!("dmbd request output: client write failed ({error}); cancelling the request, session kept");
            }
            result
        }))
    });
    OutputBinding
}
/// Watches a request's client while the request runs: a client that closes its end (killed, capped, Ctrl-C) cancels the
/// request even when nothing is written for minutes, so a dead client's build does not keep its CPU, slot and memory. The probe
/// is a non-consuming peek every `CLIENT_PROBE`, skipped while a writer holds the stream.
pub(crate) struct ClientWatch {
    stop: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
const CLIENT_PROBE: Duration = Duration::from_millis(500);
fn watch_client(stream: Arc<Mutex<transport::Stream>>, token: control::Cancellation, what: String) -> ClientWatch {
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_in = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("dmbd-client-watch".into())
        .spawn(move || {
            while !stop_in.load(std::sync::atomic::Ordering::Acquire) {
                let alive = match stream.try_lock() {
                    Ok(stream) => transport::peer_alive(&stream),
                    Err(std::sync::TryLockError::Poisoned(stream)) => transport::peer_alive(&stream.into_inner()),
                    Err(std::sync::TryLockError::WouldBlock) => true,
                };
                if !alive {
                    token.cancel();
                    eprintln!("dmbd client watch: the client of {what} disconnected; cancelling the request, session kept");
                    return;
                }
                std::thread::park_timeout(CLIENT_PROBE);
            }
        })
        .ok();
    ClientWatch { stop, thread }
}
impl Drop for ClientWatch {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}
/// Send a request's last reply and stop sending it output. Nothing after the reply goes to the client: it exits on the reply, and
/// a write to its closing pipe retries `ERROR_NO_DATA` until the build deadline (30 min) while the request's slot stays held, so
/// the next request waited behind a post-reply line (the patch-base spill's). Later lines go to the daemon's own log.
fn reply_and_detach(
    stream: &Mutex<transport::Stream>,
    reply: &protocol::Reply,
    output: OutputBinding,
) -> io::Result<()> {
    let result = protocol::send(&mut *stream.lock().unwrap_or_else(|e| e.into_inner()), reply);
    drop(output);
    result
}
pub fn serve() -> io::Result<()> {
    // Held until a clean return: leaving it behind marks this daemon as having died.
    let _trace = crash_trace::install();
    // A resident session replaces large published claim groups on every request.
    dm_session::release_replaced_in_background(true);
    // A resident process reads compressed segments into private heap that lives as long as the segment is open: it writes plain ones.
    dm_cache::set_compress_writes(false);
    // A request's `DMB_TIMINGS_DETAIL=1` timeline goes to its client with the rest of its output (the daemon's own stderr is not kept).
    dm_profile::set_detail_writer(emit_stderr);
    service::serve()
}
pub fn compiler_identity() -> io::Result<u128> {
    // Identity belongs to this running compiler generation. A replacement on disk
    // must produce a different client identity, not relabel an already-loaded daemon.
    static LOADED_IDENTITY: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    if let Some(identity) = LOADED_IDENTITY.get() {
        return Ok(*identity);
    }
    let identity = hash_compiler_image()?;
    Ok(*LOADED_IDENTITY.get_or_init(|| identity))
}
fn hash_compiler_image() -> io::Result<u128> {
    let _profile = dm_profile::stage("filesystem.compiler_identity");
    use std::io::Read;
    let mut input = std::fs::File::open(std::env::current_exe()?)?;
    let mut hash = xxhash_rust::xxh3::Xxh3::new();
    let mut bytes = [0; 65536];
    loop {
        let count = dm_profile::io_call(|| input.read(&mut bytes), |count| (*count as u64, 0))?;
        if count == 0 {
            break;
        }
        hash.update(&bytes[..count]);
    }
    Ok(hash.digest128())
}
/// Profile requests remain local: concurrent daemon process counters cannot certify them.
pub fn route(
    request: crate::request::BuildRequest,
) -> Result<crate::request::BuildOutcome, Box<dyn std::error::Error>> {
    let mut request = request;
    if request.cache_root.is_none() {
        request.cache_root = Some(crate::request::client_cache_root()?);
    }
    if let Some(root) = &mut request.cache_root {
        if !root.is_absolute() {
            *root = std::env::current_dir()?.join(&*root);
        }
    }
    if request.no_daemon || request.trace_path.is_some() {
        return crate::request_runner::run_build_in_exiting_process(request);
    }
    // Supervisors may require an already-owned server and prohibit lifecycle changes.
    let allow_lifecycle = std::env::var_os("DMB_DAEMON_AUTOSTART").is_none_or(|value| value != "0");
    let cwd = std::env::current_dir()?;
    if !request.project.is_absolute() {
        request.project = cwd.join(&request.project);
    }
    for path in [
        &mut request.engine_template,
        &mut request.output_store,
        &mut request.record_inputs,
        &mut request.replay_inputs,
        &mut request.artifact_directory,
    ] {
        if let Some(value) = path.as_mut() {
            if !value.is_absolute() {
                *value = cwd.join(&*value);
            }
        }
    }
    crate::client_marks::mark("client.route", String::new);
    let identity = compiler_identity()?;
    crate::client_marks::mark("client.compiler_identity", String::new);
    let endpoint = transport::Endpoint::generation(identity)?;
    let mut started = false;
    let mut attempts = 0u32;
    let mut lifecycle = lifecycle_deadline::LifecycleDeadline::new(std::time::Instant::now());
    loop {
        let remaining = lifecycle.remaining(std::time::Instant::now())?;
        attempts += 1;
        let connection = transport::connect(&endpoint);
        crate::client_marks::mark("client.connect", || match &connection {
            Ok(_) => format!("attempt={attempts} ok"),
            Err(error) => format!(
                "attempt={attempts} error={error} os={:?} listener_absent={} started={started}",
                error.raw_os_error(),
                listener_absent(error)
            ),
        });
        if let Ok(mut stream) = connection {
            transport::set_timeout(&mut stream, remaining)?;
            protocol::send(
                &mut stream,
                &protocol::Request::Hello {
                    version: protocol::VERSION,
                    compiler: identity,
                },
            )?;
            let hello = protocol::receive::<protocol::Reply>(&mut stream)?;
            crate::client_marks::mark("client.hello_reply", || match &hello {
                protocol::Reply::Hello { retiring, .. } => format!("retiring={retiring}"),
                _ => "unexpected".to_owned(),
            });
            match hello {
                protocol::Reply::Hello {
                    version,
                    compiler,
                    retiring,
                } if version == protocol::VERSION && compiler == identity && !retiring => {
                    transport::set_timeout(&mut stream, transport::BUILD_DEADLINE)?;
                    protocol::send(&mut stream, &protocol::Request::Build(request))?;
                    crate::client_marks::mark("client.request_sent", String::new);
                    let mut first = true;
                    loop {
                        let reply = protocol::receive::<protocol::Reply>(&mut stream)?;
                        if std::mem::take(&mut first) {
                            crate::client_marks::mark("client.first_reply", String::new);
                        }
                        match reply {
                            protocol::Reply::Accepted => {
                                crate::client_marks::mark("client.accepted", String::new);
                            }
                            protocol::Reply::Diagnostic { stdout, bytes } => {
                                use std::io::Write;
                                if stdout {
                                    io::stdout().lock().write_all(&bytes)?;
                                } else {
                                    io::stderr().lock().write_all(&bytes)?;
                                }
                            }
                            protocol::Reply::Completed(outcome) => {
                                crate::client_marks::mark("client.completed", String::new);
                                return Ok(outcome);
                            }
                            protocol::Reply::Rejected(error) => return Err(error.into()),
                            _ => return Err("unexpected daemon reply".into()),
                        }
                    }
                }
                protocol::Reply::Hello { .. } if !allow_lifecycle => {
                    return Err(
                        "existing daemon is incompatible or retiring; lifecycle changes disabled"
                            .into(),
                    );
                }
                protocol::Reply::Hello {
                    version,
                    compiler,
                    retiring: true,
                } if version == protocol::VERSION && compiler == identity => {
                    // Explicit retirement of THIS identical compiler must drain
                    // before restarting its same endpoint. Different generations
                    // never enter this wait; each has a separate listener.
                    lifecycle.retiring(std::time::Instant::now())?;
                    started = false;
                    protocol::send(&mut stream, &protocol::Request::Retire)?;
                    let _ = protocol::receive::<protocol::Reply>(&mut stream);
                }
                _ => return Err("invalid compiler-generation daemon handshake".into()),
            }
        } else if !allow_lifecycle {
            return Err("required existing daemon is unavailable; autostart disabled".into());
        } else if let Err(error) = connection {
            // Busy pipes and transient failures are not evidence that the old
            // generation has drained. Only an absent listener permits replacement.
            if listener_absent(&error) {
                lifecycle.unavailable(std::time::Instant::now())?;
                if !started && resident::same_binary_draining() {
                    // The daemon of this same executable is draining and exits as soon as its builds finish; starting a
                    // second one beside it doubled resident memory. Wait for it instead.
                    crate::client_marks::mark("client.waiting_for_draining_daemon", String::new);
                } else if !started {
                    // A different compiler version never retires this one: every version has its own endpoint and daemon.
                    crate::client_marks::mark("client.daemon_start", String::new);
                    start()?;
                    started = true;
                }
            }
        }
        let remaining = lifecycle.remaining(std::time::Instant::now())?;
        std::thread::sleep(Duration::from_millis(100).min(remaining));
    }
}
/// Ask the daemon of the current `DMB_DAEMON_NAMESPACE` (any compiler generation) to retire. Retirement drains running
/// builds before the process exits, so a busy daemon is never cut off. Used by the build tooling's resident-daemon cap.
/// Returns Ok(false) when no daemon listens.
pub fn retire_namespace() -> io::Result<bool> {
    let discovery = transport::Endpoint::discovery()?;
    let mut stream = match transport::connect(&discovery) {
        Ok(stream) => stream,
        Err(error) if listener_absent(&error) => return Ok(false),
        Err(error) => return Err(error),
    };
    transport::set_timeout(&mut stream, Duration::from_secs(5))?;
    protocol::send(
        &mut stream,
        &protocol::Request::Hello {
            version: protocol::VERSION,
            compiler: compiler_identity()?,
        },
    )?;
    match protocol::receive::<protocol::Reply>(&mut stream)? {
        protocol::Reply::Hello { retiring: true, .. } => Ok(true),
        protocol::Reply::Hello { .. } => {
            protocol::send(&mut stream, &protocol::Request::Retire)?;
            match protocol::receive::<protocol::Reply>(&mut stream)? {
                protocol::Reply::Retiring => Ok(true),
                _ => Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "daemon did not acknowledge retirement",
                )),
            }
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid discovery daemon handshake",
        )),
    }
}
fn listener_absent(error: &io::Error) -> bool {
    if error.kind() == io::ErrorKind::NotFound {
        return true;
    }
    #[cfg(unix)]
    if error.kind() == io::ErrorKind::ConnectionRefused {
        return true;
    }
    false
}

fn start() -> io::Result<()> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command
        .arg("--serve-daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr({
            let directory = resident::state_dir();
            std::fs::create_dir_all(&directory)?;
            resident::rotate_lifecycle_log(&directory);
            std::process::Stdio::from(
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(directory.join("lifecycle.log"))?,
            )
        });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
        keep_standard_handles_from_daemon();
    }
    command.spawn()?;
    Ok(())
}

/// Windows passes every inheritable handle of this process to a child, not only the three the child is given as its standard
/// streams. This client's own stdout and stderr are inheritable (that is how it got them), so a daemon started here kept its
/// caller's pipe open for as long as it lived: a caller reading that pipe to the end (`runCaptured` in the build, a shell's
/// `$(...)`) waited for the daemon's idle exit, about half an hour, after the client had answered and gone. Clearing the flag on
/// this process's handles changes nothing for it; a later child given `Stdio::inherit()` gets its own inheritable duplicates.
#[cfg(windows)]
fn keep_standard_handles_from_daemon() {
    use std::os::windows::io::AsRawHandle;
    unsafe extern "system" {
        fn SetHandleInformation(handle: *mut std::ffi::c_void, mask: u32, flags: u32) -> i32;
    }
    const HANDLE_FLAG_INHERIT: u32 = 1;
    let handles = [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ];
    for handle in handles {
        if !handle.is_null() {
            // SAFETY: the handle is this process's own standard handle; a failure (a closed or console handle) is harmless.
            unsafe { SetHandleInformation(handle.cast(), HANDLE_FLAG_INHERIT, 0) };
        }
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn fragments_and_print_macros_preserve_exact_bytes() {
        let records = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&records);
        OUTPUT.with(|sink| {
            *sink.borrow_mut() = Some(Box::new(move |stdout, bytes| {
                captured.lock().unwrap().push((stdout, bytes.to_vec()));
                Ok(())
            }))
        });
        let _binding = OutputBinding;
        stdout_writer().write_all(b"{\"x\":").unwrap();
        stdout_writer().write_all(&[0xce]).unwrap();
        stdout_writer().write_all(&[0xbb, 0xff]).unwrap();
        crate::daemon_println!("{}", 7);
        crate::daemon_eprintln!();
        let big = vec![b'a'; 131073];
        stderr_writer().write_all(&big).unwrap();
        stdout_writer().flush().unwrap();
        let records = records.lock().unwrap();
        assert!(records.iter().all(|(_, bytes)| bytes.len() <= 65536));
        let stdout: Vec<u8> = records
            .iter()
            .filter(|(out, _)| *out)
            .flat_map(|(_, bytes)| bytes.iter().copied())
            .collect();
        assert_eq!(stdout, b"{\"x\":\xce\xbb\xff7\n");
        let stderr: Vec<u8> = records
            .iter()
            .filter(|(out, _)| !*out)
            .flat_map(|(_, bytes)| bytes.iter().copied())
            .collect();
        assert_eq!(stderr[0], b'\n');
        assert_eq!(&stderr[1..], big);
    }
    #[test]
    fn disconnected_stream_errors_are_reported_not_panicked() {
        OUTPUT.with(|sink| {
            *sink.borrow_mut() = Some(Box::new(|_, _| {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "fixture"))
            }))
        });
        let binding = OutputBinding;
        assert_eq!(
            stdout_writer().write_all(b"fragment").unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        // A departed client is not a compiler panic (a panic resets the retained session).
        assert!(std::panic::catch_unwind(|| crate::daemon_eprintln!("diagnostic")).is_ok());
        drop(binding);
    }
}
