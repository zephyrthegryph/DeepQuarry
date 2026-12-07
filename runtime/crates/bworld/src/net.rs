//! The network side of a booted world.
//!
//! One rule: only the world thread touches DM state. `world.OpenPort` (or `BWORLD_PORT` at boot, as DreamDaemon's port argument)
//! starts the server crate's listener on its own tokio runtime; every socket read and write, the framing and the cipher stay on
//! those threads. What the world must answer comes back as a [`RuntimeServerEvent`] on one queue, which the scheduler drains at
//! the start of each tick ([`crate::run::Runner::poll_net`]), in arrival order.
//!
//! Step 1 of `runtime/docs/net-inventory.md`: the stateless `0x83` query is answered by `world/Topic` on the world
//! thread. Interactive clients complete the protocol handshake but are not yet `/client` objects (step 2).
//!
//! Environment: `BWORLD_PORT` (open this port before `world/New`, as DreamDaemon's command line does; `0` any free port),
//! `BWORLD_NET_BIND` (the address to bind, default `127.0.0.1`), `BWORLD_NET_TRACE=1` (one line per network event on the world
//! thread), `RUSTYDREAM_PACKET_TRACE` (`all` or a comma-separated list of connection ids: every decrypted frame those
//! connections send or receive, one line each; server crate `runtime_listener.rs`).
//!
//! The clock: bworld's scheduler normally jumps to the next wake-up. While a port is open it follows the wall clock instead
//! (`Runner::pace`), as DreamDaemon does, so clients see ticks at `tick_lag`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use rustydream_bvm::Value;
use rustydream_server::ServerConnectionMetrics;
use rustydream_server::runtime_listener::{RuntimeListener, RuntimeServerEvent, TopicQueryReply};

use crate::world::World;

/// The port the user's own DreamDaemon serves on this machine. Our runtime never binds it.
pub const RESERVED_PORT: u16 = 1337;

pub struct Net {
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
}

impl Net {
    /// Bind `port` (0: any free port) on `BWORLD_NET_BIND` (default loopback) and start accepting.
    pub fn open(port: u16) -> Result<Self, String> {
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
        let listener = runtime.block_on(RuntimeListener::bind(SocketAddr::new(ip, port))).map_err(|e| format!("{e:#}"))?;
        let address = listener.local_addr();
        let (events_tx, events) = mpsc::channel();
        let (shutdown, shutdown_rx) = tokio::sync::watch::channel(false);
        let metrics = Arc::new(ServerConnectionMetrics::default());
        let task = runtime.spawn(listener.run(events_tx, shutdown_rx, Arc::clone(&metrics)));
        let trace = std::env::var("BWORLD_NET_TRACE").is_ok_and(|v| v != "0" && !v.is_empty());
        eprintln!("[net] listening on {address}");
        Ok(Self { runtime, shutdown, events, task: Some(task), port: address.port(), address, metrics, trace, anchor: None })
    }

    /// Every event the I/O side has queued since the last call, in arrival order.
    pub fn drain(&self) -> Vec<RuntimeServerEvent> {
        self.events.try_iter().collect()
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

/// Answer one event from the I/O side on the world thread.
pub fn handle_event(runner: &mut crate::run::Runner, event: RuntimeServerEvent) {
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
        other => {
            // Interactive sessions are step 2: counted, not served.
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
        RuntimeServerEvent::PromptReply { .. } => "PromptReply",
        RuntimeServerEvent::AlertReply { .. } => "AlertReply",
        RuntimeServerEvent::TopicQuery { .. } => "TopicQuery",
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
    match Net::open(port) {
        Ok(net) => {
            world.net = Some(net);
            1.0
        }
        Err(e) => {
            eprintln!("[net] OpenPort({port}) failed: {e}");
            world.gap(format!("note: world.OpenPort failed ({e})"));
            0.0
        }
    }
}
