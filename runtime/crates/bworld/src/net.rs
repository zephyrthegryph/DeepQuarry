//! The network side of a booted world.
//!
//! One rule: only the world thread touches DM state. `world.OpenPort` (or `BWORLD_PORT` at boot, as DreamDaemon's port argument)
//! starts the server crate's listener on its own tokio runtime; every socket read and write, the framing and the cipher stay on
//! those threads. What the world must answer comes back as a [`RuntimeServerEvent`] on one queue, which the scheduler drains at
//! the start of each tick ([`crate::run::Runner::poll_net`]), in arrival order.
//!
//! Step 1 of `runtime/docs/net-inventory.md`: the stateless `0x83` query is answered by `world/Topic` on the world
//! thread. Step 2: an interactive client is logged in during its bootstrap, as DreamDaemon does it: the I/O side publishes
//! `ClientLogin` after the client's phase-two acknowledgement and waits; the world thread makes the `/client`, runs
//! `/client/New` and answers on the connection's queue (`client.rs`). A closed connection runs `/client/Del` and `Logout()`.
//!
//! Environment: `BWORLD_PORT` (open this port before `world/New`, as DreamDaemon's command line does; `0` any free port),
//! `BWORLD_NET_BIND` (the address to bind, default `127.0.0.1`), `BWORLD_NET_TRACE=1` (one line per network event on the world
//! thread), `RUSTYDREAM_PACKET_TRACE` (`all` or a comma-separated list of connection ids: every decrypted frame those
//! connections send or receive, one line each; server crate `runtime_listener.rs`).
//!
//! The clock: bworld's scheduler normally jumps to the next wake-up. While a port is open it follows the wall clock instead
//! (`Runner::pace`), as DreamDaemon does, so clients see ticks at `tick_lag`.

use std::collections::{BTreeMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use rustydream_bvm::Value;
use rustydream_server::runtime_listener::{RuntimeListener, RuntimeListenerOptions, RuntimeServerEvent, TopicQueryReply, WorldPhaseTwo};
use rustydream_server::{RuntimeResourceCatalog, RuntimeWorldLayout, ServerConnectionMetrics};

use crate::world::World;

/// The port the user's own DreamDaemon serves on this machine. Our runtime never binds it.
pub const RESERVED_PORT: u16 = 1337;

pub struct Net {
    _timer: TimerPeriod,
    runtime: tokio::runtime::Runtime,
    shutdown: tokio::sync::watch::Sender<bool>,
    events: mpsc::Receiver<RuntimeServerEvent>,
    task: Option<tokio::task::JoinHandle<anyhow::Result<()>>>,
    /// The bound port (`world.port`).
    pub port: u16,
    pub address: SocketAddr,
    pub metrics: Arc<ServerConnectionMetrics>,
    /// `BWORLD_NET_TRACE=1`.
    pub trace: bool,
    /// The wall-clock instant and world time the pacing counts from (set at the first tick after the port opened).
    pub(crate) anchor: Option<(std::time::Instant, f32)>,
    /// The resources the listener serves (from the world's `.rsc`).
    pub catalog: Arc<RuntimeResourceCatalog>,
    /// Client events taken off the queue and not yet answered, per connection, in arrival order (see [`Inbox`]).
    pub(crate) inbox: Inbox,
    /// Input latency: for every input answered, the time from its arrival on the queue to the end of its DM call
    /// (`BWORLD_NET_LATENCY=1`, or a test): what [`Self::input_latency`] summarises.
    pub latency: Option<Vec<Duration>>,
    /// World-thread time spent answering inputs (verbs, movement, links): the per-input cost.
    pub input_busy: Duration,
    pub inputs: u64,
}

/// Inputs of one client the world thread answers in one tick before every other client's waiting input goes first (the
/// round-robin budget). A client past it is served only when nobody within budget waits; the others are never held up
/// behind it. Logins and disconnects are not counted (they are not input).
pub const INPUT_BUDGET_PER_TICK: u32 = 32;

/// The world thread's side of the input path: per-connection queues drained round-robin under [`INPUT_BUDGET_PER_TICK`],
/// with movement coalesced. The I/O side already decoded and validated each event and applied the connection's flood
/// guard (`InputRate`, server crate); what arrives here is a typed event, moved, never parsed.
#[derive(Default)]
pub(crate) struct Inbox {
    queues: BTreeMap<u64, VecDeque<(RuntimeServerEvent, Instant)>>,
    /// Inputs answered per connection this tick.
    spent: BTreeMap<u64, u32>,
    /// Round-robin order: the connection served last.
    cursor: u64,
    /// Events not tied to a client (`0x83` queries): answered first, in order.
    queries: VecDeque<RuntimeServerEvent>,
    /// Movement keys merged into a queued one (the newest direction wins).
    pub(crate) coalesced: u64,
}

fn connection_of(event: &RuntimeServerEvent) -> Option<u64> {
    match event {
        RuntimeServerEvent::TopicQuery { .. } => None,
        RuntimeServerEvent::InteractiveReady { connection, .. }
        | RuntimeServerEvent::InteractiveDisconnected { connection, .. }
        | RuntimeServerEvent::ClientLogin { connection, .. }
        | RuntimeServerEvent::InvokeVerb { connection, .. }
        | RuntimeServerEvent::Movement { connection, .. }
        | RuntimeServerEvent::Topic { connection, .. }
        | RuntimeServerEvent::Mouse { connection, .. }
        | RuntimeServerEvent::PromptReply { connection, .. }
        | RuntimeServerEvent::AlertReply { connection, .. }
        | RuntimeServerEvent::WingetReply { connection, .. } => Some(connection.0),
    }
}

/// Inputs count against the budget; the connection's lifecycle events do not.
fn is_input(event: &RuntimeServerEvent) -> bool {
    !matches!(
        event,
        RuntimeServerEvent::TopicQuery { .. }
            | RuntimeServerEvent::InteractiveReady { .. }
            | RuntimeServerEvent::InteractiveDisconnected { .. }
            | RuntimeServerEvent::ClientLogin { .. }
            // An answer the world asked for: never dropped, or the asking proc stays parked.
            | RuntimeServerEvent::WingetReply { .. }
    )
}

impl Inbox {
    fn push(&mut self, event: RuntimeServerEvent, at: Instant) {
        let Some(c) = connection_of(&event) else {
            self.queries.push_back(event);
            return;
        };
        let q = self.queues.entry(c).or_default();
        // A movement key behind a movement key not answered yet replaces its direction (key repeat while the world is busy).
        if let RuntimeServerEvent::Movement { direction, .. } = &event {
            if let Some((RuntimeServerEvent::Movement { direction: queued, .. }, _)) = q.back_mut() {
                *queued = *direction;
                self.coalesced += 1;
                return;
            }
        }
        q.push_back((event, at));
    }

    /// The next event to answer: queries first, then one event of the next connection (after [`Self::cursor`]) that has
    /// budget left this tick; only when no client with budget left is waiting, the next over-budget one (round-robin too). A
    /// flooding client so never delays another client's input, and the world thread's idle time is not wasted on waiting.
    fn next(&mut self) -> Option<(RuntimeServerEvent, Option<Instant>)> {
        if let Some(q) = self.queries.pop_front() {
            return Some((q, None));
        }
        let order: Vec<u64> = self.queues.range(self.cursor + 1..).chain(self.queues.range(..=self.cursor)).map(|(c, _)| *c).collect();
        let pick = order
            .iter()
            .copied()
            .find(|c| {
                let spent = self.spent.get(c).copied().unwrap_or(0);
                self.queues[c].front().is_some_and(|(e, _)| !is_input(e) || spent < INPUT_BUDGET_PER_TICK)
            })
            .or_else(|| order.iter().copied().find(|c| !self.queues[c].is_empty()))?;
        let q = self.queues.get_mut(&pick).expect("connection just listed");
        let (event, at) = q.pop_front()?;
        if q.is_empty() {
            self.queues.remove(&pick);
        }
        if is_input(&event) {
            *self.spent.entry(pick).or_default() += 1;
        }
        self.cursor = pick;
        Some((event, Some(at)))
    }

    /// A new tick: every client's budget is whole again.
    pub(crate) fn new_tick(&mut self) {
        self.spent.clear();
    }

    /// True when an event waits to be answered.
    fn ready(&self) -> bool {
        !self.queries.is_empty() || !self.queues.is_empty()
    }
}

/// `timeBeginPeriod(1)` while a port is open (Windows): the world thread's wait for input or the next tick then wakes within
/// about a millisecond of its timeout instead of the default 15.6 ms timer step. Input wakes it at once either way.
struct TimerPeriod;

impl TimerPeriod {
    fn begin() -> Self {
        #[cfg(windows)]
        {
            #[link(name = "winmm")]
            unsafe extern "system" {
                fn timeBeginPeriod(p: u32) -> u32;
            }
            // SAFETY: a plain Win32 call with a constant argument; paired with `timeEndPeriod` in `drop`.
            unsafe {
                timeBeginPeriod(1);
            }
        }
        Self
    }
}

impl Drop for TimerPeriod {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            #[link(name = "winmm")]
            unsafe extern "system" {
                fn timeEndPeriod(p: u32) -> u32;
            }
            // SAFETY: undoes the `timeBeginPeriod(1)` of `begin`.
            unsafe {
                timeEndPeriod(1);
            }
        }
    }
}

impl Net {
    /// Bind `port` (0: any free port) on `BWORLD_NET_BIND` (default loopback) and start accepting. Clients log in through the
    /// world (`RuntimeListenerOptions::world_login`); `rsc` is the program's `.rsc`, whose resources the client is offered;
    /// `hub` is `world.hub`.
    pub fn open(port: u16, rsc: Option<&std::path::Path>, phase_two: WorldPhaseTwo, hub: &'static str) -> Result<Self, String> {
        Self::open_with(
            port,
            rsc,
            RuntimeListenerOptions { world_login: true, world_phase_two: Some(phase_two), world_hub: hub, ..Default::default() },
        )
    }

    /// [`Self::open`] with explicit listener options (a replay test pins the handshake).
    pub fn open_with(port: u16, rsc: Option<&std::path::Path>, options: RuntimeListenerOptions) -> Result<Self, String> {
        if port == RESERVED_PORT {
            return Err(format!("port {RESERVED_PORT} is the local DreamDaemon's; the runtime does not bind it"));
        }
        let ip: IpAddr = match std::env::var("BWORLD_NET_BIND") {
            Ok(s) if !s.trim().is_empty() => s.trim().parse().map_err(|e| format!("BWORLD_NET_BIND {s:?}: {e}"))?,
            _ => IpAddr::V4(Ipv4Addr::LOCALHOST),
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("bworld-net")
            .enable_all()
            .build()
            .map_err(|e| format!("network runtime: {e}"))?;
        let catalog = match rsc.filter(|p| p.is_file()) {
            Some(rsc) => {
                let root = rsc.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
                RuntimeResourceCatalog::from_project_with_rsc(root, Vec::new(), Some(rsc)).map_err(|e| format!("resource catalog from {}: {e:#}", rsc.display()))?
            }
            None => RuntimeResourceCatalog::default(),
        };
        let listener = runtime
            .block_on(RuntimeListener::bind_with_resources_and_layout(
                SocketAddr::new(ip, port),
                catalog.clone(),
                RuntimeWorldLayout::uniform([1, 1, 1]).map_err(|e| format!("{e:#}"))?,
            ))
            .map_err(|e| format!("{e:#}"))?
            .with_options(options);
        let address = listener.local_addr();
        let (events_tx, events) = mpsc::channel();
        let (shutdown, shutdown_rx) = tokio::sync::watch::channel(false);
        let metrics = Arc::new(ServerConnectionMetrics::default());
        let task = runtime.spawn(listener.run(events_tx, shutdown_rx, Arc::clone(&metrics)));
        let trace = std::env::var("BWORLD_NET_TRACE").is_ok_and(|v| v != "0" && !v.is_empty());
        eprintln!("[net] listening on {address}");
        let latency = std::env::var("BWORLD_NET_LATENCY").is_ok_and(|v| v != "0" && !v.is_empty()).then(Vec::new);
        Ok(Self {
            _timer: TimerPeriod::begin(),
            runtime,
            shutdown,
            events,
            task: Some(task),
            port: address.port(),
            address,
            metrics,
            trace,
            anchor: None,
            catalog: Arc::new(catalog),
            inbox: Inbox::default(),
            latency,
            input_busy: Duration::ZERO,
            inputs: 0,
        })
    }

    /// Move every event the I/O side has queued since the last call into the inbox (arrival order per connection).
    pub(crate) fn collect(&mut self) {
        let now = Instant::now();
        while let Ok(event) = self.events.try_recv() {
            self.inbox.push(event, now);
        }
    }

    /// The next event to answer under the round-robin budget (see [`Inbox`]), with when it arrived.
    pub(crate) fn next_event(&mut self) -> Option<(RuntimeServerEvent, Option<Instant>)> {
        self.inbox.next()
    }

    /// Block the world thread until an event arrives or `timeout` passes; the event joins the inbox. Returns at once when
    /// the inbox already holds something to answer. This is the world thread's idle wait: input wakes it immediately
    /// (no poll interval), and the timeout is the next tick.
    pub(crate) fn wait(&mut self, timeout: Duration) {
        if self.inbox.ready() {
            return;
        }
        if let Ok(event) = self.events.recv_timeout(timeout) {
            self.inbox.push(event, Instant::now());
        }
    }

    /// Input-to-DM latency over every input answered since the port opened (needs `BWORLD_NET_LATENCY=1` or
    /// [`Self::latency`] set): (count, p50, p95, max).
    pub fn input_latency(&self) -> Option<(usize, Duration, Duration, Duration)> {
        let mut v = self.latency.clone()?;
        if v.is_empty() {
            return None;
        }
        v.sort();
        Some((v.len(), v[v.len() / 2], v[(v.len() * 95 / 100).min(v.len() - 1)], v[v.len() - 1]))
    }

    /// Movement keys merged into a queued one so far.
    pub fn coalesced(&self) -> u64 {
        self.inbox.coalesced
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
        if let Some(task) = self.task.take() {
            let _ = self.runtime.block_on(async { tokio::time::timeout(Duration::from_secs(2), task).await });
        }
    }
}

/// Answer one event from the I/O side on the world thread; `arrived` is when it reached the inbox (for the latency record).
pub fn handle_event(runner: &mut crate::run::Runner, event: RuntimeServerEvent, arrived: Option<Instant>) {
    let input = is_input(&event);
    let started = Instant::now();
    handle_event_inner(runner, event);
    if input {
        if let Some(net) = runner.world.net.as_mut() {
            let end = Instant::now();
            net.input_busy += end - started;
            net.inputs += 1;
            if let (Some(l), Some(at)) = (net.latency.as_mut(), arrived) {
                l.push(end - at);
            }
        }
    }
}

fn handle_event_inner(runner: &mut crate::run::Runner, event: RuntimeServerEvent) {
    let trace = runner.world.net.as_ref().is_some_and(|n| n.trace);
    match event {
        RuntimeServerEvent::TopicQuery { peer, topic, reply } => {
            let answer = world_topic(runner, peer, &topic);
            if trace {
                eprintln!("[net] topic query from {peer}: {:?} -> {answer:?}", String::from_utf8_lossy(&topic));
            }
            // The I/O task may have given up (timeout, closed socket): nothing waits for the answer then.
            let _ = reply.send(answer);
        }
        RuntimeServerEvent::ClientLogin { connection, peer, identity, outbound } => {
            crate::client::login(runner, connection, peer, identity, outbound);
        }
        RuntimeServerEvent::InteractiveDisconnected { connection, .. } => {
            crate::client::logout(runner, connection, None);
        }
        RuntimeServerEvent::InvokeVerb { connection, verb_index, arguments } => {
            crate::client::invoke_verb(runner, connection, verb_index, arguments);
        }
        RuntimeServerEvent::Movement { connection, direction } => {
            crate::client::movement(runner, connection, direction);
        }
        RuntimeServerEvent::Topic { connection, topic } => {
            crate::client::topic(runner, connection, &topic);
        }
        RuntimeServerEvent::Mouse { connection, operation, target, values } => {
            crate::client::mouse(runner, connection, operation, target, values);
        }
        RuntimeServerEvent::PromptReply { connection, prompt_id, value } => {
            crate::client::prompt_reply(runner, connection, prompt_id, value);
        }
        RuntimeServerEvent::AlertReply { connection, prompt_id, button } => {
            let v = if button.is_empty() { Value::Null } else { Value::bytes(&button) };
            if trace {
                eprintln!("[net] c{} alert {prompt_id} answered {:?}", connection.0, String::from_utf8_lossy(&button));
            }
            runner.world.prompt_reply(connection, prompt_id, v);
        }
        RuntimeServerEvent::WingetReply { connection, value } => runner.world.winget_reply(connection, &value),
        #[allow(unreachable_patterns)]
        other => {
            runner.world.gap(format!("note: network event not handled yet ({})", event_name(&other)));
            if trace {
                eprintln!("[net] event not handled yet: {other:?}");
            }
        }
    }
}

fn event_name(event: &RuntimeServerEvent) -> &'static str {
    match event {
        RuntimeServerEvent::InteractiveReady { .. } => "InteractiveReady",
        RuntimeServerEvent::InteractiveDisconnected { .. } => "InteractiveDisconnected",
        RuntimeServerEvent::InvokeVerb { .. } => "InvokeVerb",
        RuntimeServerEvent::Movement { .. } => "Movement",
        RuntimeServerEvent::Topic { .. } => "Topic",
        RuntimeServerEvent::Mouse { .. } => "Mouse",
        RuntimeServerEvent::PromptReply { .. } => "PromptReply",
        RuntimeServerEvent::AlertReply { .. } => "AlertReply",
        RuntimeServerEvent::WingetReply { .. } => "WingetReply",
        RuntimeServerEvent::TopicQuery { .. } => "TopicQuery",
        RuntimeServerEvent::ClientLogin { .. } => "ClientLogin",
    }
}

/// `world.Topic(T, Addr, Master, Keys)` for a `0x83` query: T without its leading `?`, Addr the peer's address. The call runs
/// to its end on the world thread; a `Topic` that sleeps answers null (its fiber goes on in the scheduler).
fn world_topic(runner: &mut crate::run::Runner, peer: SocketAddr, topic: &[u8]) -> TopicQueryReply {
    let text = topic.strip_prefix(b"?").unwrap_or(topic);
    let Some(proc) = runner.vm.find_world_proc(b"Topic") else {
        return TopicQueryReply::Null;
    };
    let args = vec![Value::bytes(text), Value::text(&peer.ip().to_string()), Value::Null, Value::Null];
    match runner.call_now(proc, Value::Obj(crate::world::WORLD_OBJ), args) {
        Some(Value::Str(s)) => TopicQueryReply::Text(s.to_vec()),
        Some(Value::Num(n)) => TopicQueryReply::Number(n),
        _ => TopicQueryReply::Null,
    }
}

/// `world.OpenPort(port)`: 1 when the world listens afterwards, 0 when it cannot. `port` is a number, numeric text, null, 0 or
/// `"any"` (any free port) or `"none"` (close). A world already listening answers 1 for its own port or for any port.
pub fn open_port(world: &mut World, arg: &Value) -> f32 {
    let wanted = match arg {
        Value::Null => Some(0),
        Value::Num(n) if (0.0..=65535.0).contains(n) => Some(*n as u16),
        Value::Str(s) => match &s[..] {
            b"" | b"any" => Some(0),
            b"none" => None,
            digits => match std::str::from_utf8(digits).ok().and_then(|d| d.trim().parse::<u16>().ok()) {
                Some(p) => Some(p),
                None => return 0.0,
            },
        },
        _ => return 0.0,
    };
    let Some(port) = wanted else {
        if world.net.take().is_some() {
            eprintln!("[net] OpenPort(\"none\"): listener closed");
        }
        return 1.0;
    };
    if let Some(net) = &world.net {
        if port == 0 || net.port == port {
            return 1.0;
        }
        world.net = None;
    }
    let phase_two = world.phase_two_fields();
    let hub = world.listener_hub();
    match Net::open(port, world.rsc_path.as_deref(), phase_two, hub) {
        Ok(net) => {
            world.attach_net(net);
            1.0
        }
        Err(e) => {
            eprintln!("[net] OpenPort({port}) failed: {e}");
            world.gap(format!("note: world.OpenPort failed ({e})"));
            0.0
        }
    }
}

impl World {
    /// `world.hub` for a listener's options ([`RuntimeListenerOptions::world_hub`]). The options are `Copy`, so the string
    /// lives for the process: one small leak per `OpenPort`.
    pub fn listener_hub(&mut self) -> &'static str {
        let hub = crate::client::text_of(&crate::client::var(self, crate::world::WORLD_OBJ, b"hub")).unwrap_or_default();
        if hub.is_empty() { "" } else { Box::leak(hub.into_boxed_str()) }
    }

    /// What phase two (`0x003b`) says about the program: `/client` overrides of `Click()` and of the built-in input procs,
    /// and `client.authenticate`.
    /// Serve clients through `net`: the world's listener, and its resource catalog for the icons appearances name.
    pub fn attach_net(&mut self, net: Net) {
        self.clients.catalog = Some(Arc::clone(&net.catalog));
        self.net = Some(net);
    }

    pub fn phase_two_fields(&mut self) -> WorldPhaseTwo {
        let Some(ty) = self.image.world.client_type.or_else(|| self.types.by_path("/client")) else { return WorldPhaseTwo::default() };
        let has = |w: &mut World, name: &[u8]| {
            let id = w.names.intern(name);
            w.types.find_proc(ty, id).is_some()
        };
        let custom_click = has(self, b"Click");
        let custom_input = [&b"North"[..], b"South", b"East", b"West", b"Northeast", b"Northwest", b"Southeast", b"Southwest", b"Center"]
            .into_iter()
            .any(|n| has(self, n));
        // `client.authenticate = 0` is not a var default of /client in the image (protocol_probe.dmb sets it and its /client
        // has no var defaults): where the .dmb keeps it is not decoded. Until it is, the operator says so with
        // `BWORLD_CLIENT_AUTHENTICATE=0`; the default is BYOND's (1).
        let auth = self.names.intern(b"authenticate");
        let authentication_disabled = match self.types.var_default(ty, auth) {
            Some(rustydream_image::Const::Number(n)) => f32::from_bits(*n) == 0.0,
            _ => std::env::var("BWORLD_CLIENT_AUTHENTICATE").is_ok_and(|v| v.trim() == "0"),
        };
        // The mouse procs the program overrides, as DreamDaemon reports them in phase two (one probe world per proc,
        // `docs/net-threads.md` "Mouse"): Click, DblClick, MouseUp/Down/Drop/Drag on `/client` or any atom; hover,
        // MouseMove and MouseWheel only on `/client` (an `/atom` override alone sets nothing).
        use rustydream_protocol::initialization::ServerPhaseTwo5161687 as P;
        let atom = self.roots.atom;
        let mut on_atom: std::collections::BTreeSet<Vec<u8>> = std::collections::BTreeSet::new();
        for def in self.image.procs.iter() {
            let (rustydream_image::ProcOwner::Type(t), Some(name)) = (def.owner, def.name) else { continue };
            if atom.is_some_and(|a| self.types.is_a(t, a)) {
                on_atom.insert(self.image.strings[name.0 as usize].to_vec());
            }
        }
        let any = |w: &mut World, name: &[u8]| has(w, name) || on_atom.contains(name);
        let custom_click = custom_click || any(self, b"Click");
        let custom_dblclick = any(self, b"DblClick");
        let mut mouse_procs = 0;
        for (name, bit) in [(&b"MouseUp"[..], P::MOUSE_UP), (b"MouseDown", P::MOUSE_DOWN), (b"MouseDrop", P::MOUSE_DROP), (b"MouseDrag", P::MOUSE_DRAG)] {
            if any(self, name) {
                mouse_procs |= bit;
            }
        }
        if has(self, b"MouseEntered") || has(self, b"MouseExited") {
            mouse_procs |= P::MOUSE_HOVER;
        }
        let mut mouse_extension = 0;
        if has(self, b"MouseMove") {
            mouse_extension |= P::EXTENSION_MOUSE_MOVE;
        }
        if has(self, b"MouseWheel") {
            mouse_extension |= P::EXTENSION_MOUSE_WHEEL;
        }
        WorldPhaseTwo { custom_click, custom_input, authentication_disabled, custom_dblclick, mouse_procs, mouse_extension }
    }
}
