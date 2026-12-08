//! Managed listener used by a booted world.
//!
//! This deliberately reuses the capture-backed, fail-closed protocol handler
//! from the research endpoint. It only adds lifetime observation: a connection
//! is published to the world after the existing protocol state machine reaches
//! resource readiness, and is unpublished when that handler ends. Topic
//! queries remain stateless and never become DM clients.

use std::{
    net::SocketAddr,
    sync::{Arc, mpsc},
};

use anyhow::{Context, Result};
use rustydream_protocol::initialization::ClientPhaseOneForm5161687;
use rustydream_protocol::packet::FixedVerbArgumentDescriptor;
use rustydream_protocol::typed_value::OwnedClientTypedValue;
use tokio::{
    net::TcpListener,
    sync::{mpsc as tokio_mpsc, watch},
    task::JoinSet,
};

use crate::{
    RuntimeAppearance, RuntimeResourceCatalog, RuntimeWorldLayout, ServerConnectionMetrics,
    client_lifecycle::ConnectionId,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeServerCommand {
    SetClientMobAppearance {
        appearance: RuntimeAppearance,
        verb_indices: Vec<u16>,
        bind_reference: bool,
    },
    RegisterVerb {
        index: u16,
        name: String,
        description: String,
        category: String,
        arguments: Vec<FixedVerbArgumentDescriptor>,
        attributes: u32,
    },
    TargetedOutput {
        text: Vec<u8>,
        control: Vec<u8>,
    },
    Browse {
        html: Vec<u8>,
        options: Vec<u8>,
        operation: u8,
    },
    Winset {
        control: Vec<u8>,
        parameters: Vec<u8>,
    },
    InterfaceQuery {
        control: Vec<u8>,
    },
    /// `winget()`/`winexists()` (`0x00a9`, the payload built by the world: `docs/net-threads.md` "winget"). The client answers
    /// each with a [`RuntimeServerEvent::WingetReply`], in order.
    Winget {
        payload: Vec<u8>,
    },
    BrowseResource {
        logical_path: String,
        filename: String,
    },
    /// `output(file, control)`: DreamDaemon sends the file's plain metadata with `##action=output_file;window=<control>`
    /// (`0x009f`); the client pulls the content or reports it has the file.
    OutputFile {
        logical_path: String,
        control: String,
    },
    Prompt {
        prompt_id: u32,
        title: Vec<u8>,
        default_value: Vec<u8>,
        message: Vec<u8>,
        input_flags: u32,
    },
    Alert {
        prompt_id: u32,
        title: Vec<u8>,
        message: Vec<u8>,
        buttons: Vec<Vec<u8>>,
    },
    /// `client << sound(...)`: a sound command (`0x006d`). `file` is the sound's resource path (registered for the client
    /// if it has not got it; the server fills `command.resource_index`); `None` with `resource_index` 0xffff stops the channel.
    Sound {
        file: Option<String>,
        command: rustydream_protocol::ui::SoundCommand,
    },
    /// `mob << "text"` / `client << "text"`: incoming text (`0x0027`) for the default output control.
    Text {
        text: Vec<u8>,
    },
    /// The world ran `/client/New` (and through it `Login()`) for a [`RuntimeServerEvent::ClientLogin`]. Everything the
    /// world queued on this connection before it is the login's own output, sent inside the bootstrap where DreamDaemon
    /// sends it (after `0x0071`, before the map).
    LoginComplete(Box<RuntimeLogin>),
    /// `/client/New` returned null: the connection is closed.
    LoginRefused,
    /// `del(client)` after login (a kick): the connection is closed; its disconnect event follows as for a client that left.
    Disconnect,
}

/// What the world thread hands the I/O task when a login completes: the world as the bootstrap describes it, after
/// `Login()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeLogin {
    /// World settings, map size and the turf and area composition (with their appearances).
    pub layout: Arc<RuntimeWorldLayout>,
    /// The view-center appearance `0x0038` names (DreamDaemon's is named "client").
    pub view_center: RuntimeAppearance,
    /// The client's mob, when `/client/New` gave it one.
    pub mob: Option<RuntimeLoginMob>,
    /// The map as the client first sees it (the login forms of `0x0008`, `0x0007` and `0x006a`); `None`: the world
    /// publishes no map, and a typed initial index stands in.
    pub map: Option<crate::mapfeed::MapFrame>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeLoginMob {
    /// The mob's appearance (its `id` is the world's appearance id; its `verbs` are the client's, registered with
    /// `RegisterVerb` before `LoginComplete`).
    pub appearance: RuntimeAppearance,
}

/// How a listener serves its connections.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RuntimeListenerOptions {
    /// Use the pinned 516.1687 server handshake (the key material of the retained captures), so a recorded client
    /// stream can be replayed against the server. Tests only; `RUSTYDREAM_PINNED_SERVER_HANDSHAKE` does the same.
    pub pinned_handshake: bool,
    /// The world logs the client in during the bootstrap (DreamDaemon's order): after the phase-two acknowledgement the
    /// connection is published as [`RuntimeServerEvent::ClientLogin`] and the bootstrap waits for
    /// [`RuntimeServerCommand::LoginComplete`]. Without it the connection is published after resource readiness
    /// ([`RuntimeServerEvent::InteractiveReady`]) and the bootstrap comes from the listener's fixed layout.
    pub world_login: bool,
    /// Phase two (`0x003b`) from the world rather than the pinned CHOMP template (world-login listeners): these are the
    /// fields the differential captures tie to the program (`initialization-packets-516.1687.md`).
    pub world_phase_two: Option<WorldPhaseTwo>,
    /// `world.hub` (phase three `0x00ef`, the server information `0x0072` and the interface `0x00af` carry it; empty for
    /// none). `'static` keeps the options `Copy`: a world leaks its one hub string once when it opens the port.
    pub world_hub: &'static str,
    /// The per-connection input flood guard (see [`InputRate`]).
    pub input_rate: InputRate,
}

/// The flood guard on a connection's input, applied on its I/O task before anything reaches the world thread: a token
/// bucket of `burst` inputs refilled at `per_second`. An input past it is dropped and counted (verbs, movement, links,
/// prompt replies, mouse and keys; never the login or the disconnect). A human player stays far below the default
/// (key repeat is about 30 a second); the world thread's own round-robin budget ([`rustydream_bworld`'s `net.rs`]) keeps a
/// client inside the limit from starving the others. `per_second == 0` turns the guard off (benchmarks).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputRate {
    pub per_second: f64,
    pub burst: f64,
}

impl Default for InputRate {
    fn default() -> Self {
        Self { per_second: 240.0, burst: 480.0 }
    }
}

/// What phase two says about the program (`ServerPhaseTwo5161687`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldPhaseTwo {
    /// `/client/Click()` is overridden in DM.
    pub custom_click: bool,
    /// A built-in client input proc (`North()` ... or `Click()`) is overridden in DM.
    pub custom_input: bool,
    /// `client.authenticate` is 0.
    pub authentication_disabled: bool,
    /// A `DblClick()` override (on `/client` or an atom).
    pub custom_dblclick: bool,
    /// The phase-two mouse word: `ServerPhaseTwo5161687::MOUSE_*` bits of the mouse procs the world overrides.
    pub mouse_procs: u16,
    /// The 45-byte form's extension word (`EXTENSION_MOUSE_MOVE`, `EXTENSION_MOUSE_WHEEL`), 0 for none.
    pub mouse_extension: u32,
}

/// The world's answer to a stateless `0x83` query: what `world/Topic` returned. A null (or any value that is neither text nor
/// a number) closes the query without a reply: no DreamDaemon capture of the null reply form is retained.
#[derive(Clone, Debug, PartialEq)]
pub enum TopicQueryReply {
    Text(Vec<u8>),
    Number(f32),
    Null,
}

/// Commands a connection's I/O task has not sent yet past which the world gives up on the client: a client that stopped
/// reading (a stalled socket) is dropped rather than queued for without bound. Its disconnect reaches the world as usual
/// (`/client/Del`). The map does not count against it: it is coalesced to the newest snapshot instead.
pub const CLIENT_OUTBOUND_LIMIT: usize = 8192;

/// The world's sending side of one connection's queue: every send is counted, and a send past
/// [`CLIENT_OUTBOUND_LIMIT`] unsent commands drops the client (its I/O task is cancelled, which closes the socket).
#[derive(Clone, Debug)]
pub struct ClientOutbound {
    tx: tokio_mpsc::UnboundedSender<RuntimeServerCommand>,
    queued: Arc<std::sync::atomic::AtomicUsize>,
    overflow: Arc<tokio::sync::Notify>,
    /// The connection's map slot (`mapfeed.rs`): map frames do not queue, the newest replaces the one not yet taken.
    pub map: Arc<crate::mapfeed::MapFeed>,
}

/// The queue was full (the client is being dropped) or the connection is gone.
#[derive(Debug)]
pub struct ClientGone;

impl ClientOutbound {
    pub fn send(&self, command: RuntimeServerCommand) -> Result<(), ClientGone> {
        use std::sync::atomic::Ordering;
        let queued = self.queued.fetch_add(1, Ordering::AcqRel) + 1;
        if queued > CLIENT_OUTBOUND_LIMIT {
            if queued == CLIENT_OUTBOUND_LIMIT + 1 {
                eprintln!("[net] a client stopped reading ({CLIENT_OUTBOUND_LIMIT} commands unsent): dropping it");
                self.overflow.notify_one();
            }
            return Err(ClientGone);
        }
        self.tx.send(command).map_err(|_| ClientGone)
    }

    /// A connection queue outside a listener (tests, other world hosts).
    pub fn channel() -> (Self, ClientOutboundReceiver) {
        let (outbound, receiver, _) = client_outbound_channel();
        (outbound, receiver)
    }

    /// Commands queued and not yet taken by the I/O task.
    pub fn queued(&self) -> usize {
        self.queued.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// The I/O task's receiving side of [`ClientOutbound`].
#[derive(Debug)]
pub struct ClientOutboundReceiver {
    rx: tokio_mpsc::UnboundedReceiver<RuntimeServerCommand>,
    queued: Arc<std::sync::atomic::AtomicUsize>,
    pub map: Arc<crate::mapfeed::MapFeed>,
}

impl ClientOutboundReceiver {
    /// A command without waiting (tests and synchronous drains).
    pub fn try_recv(&mut self) -> Result<RuntimeServerCommand, tokio_mpsc::error::TryRecvError> {
        let command = self.rx.try_recv()?;
        self.queued.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
        Ok(command)
    }

    pub async fn recv(&mut self) -> Option<RuntimeServerCommand> {
        let command = self.rx.recv().await?;
        self.queued.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
        Some(command)
    }
}

fn client_outbound_channel() -> (ClientOutbound, ClientOutboundReceiver, Arc<tokio::sync::Notify>) {
    let (tx, rx) = tokio_mpsc::unbounded_channel();
    let queued = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let overflow = Arc::new(tokio::sync::Notify::new());
    let map = Arc::new(crate::mapfeed::MapFeed::default());
    (
        ClientOutbound { tx, queued: Arc::clone(&queued), overflow: Arc::clone(&overflow), map: Arc::clone(&map) },
        ClientOutboundReceiver { rx, queued, map },
        overflow,
    )
}

/// One value of a mouse command: the client sends references (tag 0: a kind byte and a u32) beside numbers and text.
#[derive(Clone, Debug, PartialEq)]
pub enum MouseValue {
    Null,
    Num(f32),
    Text(Vec<u8>),
    Target(crate::mapfeed::MouseTarget),
}

#[derive(Clone, Debug)]
pub enum RuntimeServerEvent {
    /// A stateless `0x83` query (not a client). The world thread calls `world/Topic` and sends its result on `reply`; the I/O
    /// task waits a bounded time for it.
    TopicQuery {
        peer: SocketAddr,
        /// The request text as sent, usually with its leading `?`.
        topic: Vec<u8>,
        reply: tokio_mpsc::UnboundedSender<TopicQueryReply>,
    },
    InteractiveReady {
        connection: ConnectionId,
        peer: SocketAddr,
        /// Strictly decoded identity evidence. This is not itself a ckey or
        /// an authentication decision; the world-owned provider must resolve
        /// it before `/client` allocation.
        identity: Option<ClientPhaseOneForm5161687>,
        outbound: ClientOutbound,
    },
    InteractiveDisconnected {
        connection: ConnectionId,
        peer: SocketAddr,
    },
    /// A client reached the login point of the bootstrap ([`RuntimeListenerOptions::world_login`]). The world creates the
    /// `/client`, runs `/client/New`, queues what the login produced on `outbound` and ends with
    /// [`RuntimeServerCommand::LoginComplete`] or [`RuntimeServerCommand::LoginRefused`].
    ClientLogin {
        connection: ConnectionId,
        peer: SocketAddr,
        identity: ClientPhaseOneForm5161687,
        outbound: ClientOutbound,
    },
    InvokeVerb {
        connection: ConnectionId,
        verb_index: u16,
        arguments: Vec<OwnedClientTypedValue>,
    },
    Movement {
        connection: ConnectionId,
        direction: u16,
    },
    Topic {
        connection: ConnectionId,
        topic: Vec<u8>,
    },
    /// A mouse command (`0x0002` mouse form). `target` (the command's header reference) and every reference among `values`
    /// are resolved on the connection task against what the client was sent ([`crate::mapfeed::ClientMapState::resolve_cid`]).
    Mouse {
        connection: ConnectionId,
        /// The operation word (3 Click, 4 DblClick, 5 MouseUp, 6 MouseDown, 8 pointer over (Entered/Move/Exited); 7 and 0x1e
        /// keep the producer's drop and wheel slots, unproven: `docs/net-threads.md` section 5).
        operation: u16,
        target: crate::mapfeed::MouseTarget,
        values: Vec<MouseValue>,
    },
    PromptReply {
        connection: ConnectionId,
        prompt_id: u32,
        value: OwnedClientTypedValue,
    },
    AlertReply {
        connection: ConnectionId,
        prompt_id: u32,
        button: Vec<u8>,
    },
    /// The client's answer to the oldest `winget()`/`winexists()` it was sent (`0x00a9`: the text, NUL, a zero u32). It
    /// carries no id: answers come in the order of the queries (a real Dream Seeker, `docs/net-threads.md` "winget").
    WingetReply {
        connection: ConnectionId,
        value: Vec<u8>,
    },
}

tokio::task_local! {
    /// The connection id of the task when `RUSTYDREAM_PACKET_TRACE` selects it: every decrypted frame it sends or receives is
    /// printed (`lib.rs` `trace_packet`).
    pub(crate) static PACKET_TRACE: Option<u64>;
}

/// `RUSTYDREAM_PACKET_TRACE`: `all`, or a comma-separated list of connection ids (1 is the first accepted connection) whose
/// decrypted packets are printed to stderr, one line per frame with its direction, selector, length and bytes.
fn packet_trace_selects(connection: ConnectionId) -> bool {
    match std::env::var("RUSTYDREAM_PACKET_TRACE") {
        Ok(v) => v.split(',').map(str::trim).any(|t| t == "all" || t.parse::<u64>() == Ok(connection.0)),
        Err(_) => false,
    }
}

/// A bound socket which does no accepting until [`Self::run`] is called.
/// Boot code can therefore make binding and world publication an explicit,
/// ordered transition.
pub struct RuntimeListener {
    listener: TcpListener,
    local_addr: SocketAddr,
    resources: Arc<RuntimeResourceCatalog>,
    world_layout: Arc<RuntimeWorldLayout>,
    options: RuntimeListenerOptions,
}

impl RuntimeListener {
    pub fn with_options(mut self, options: RuntimeListenerOptions) -> Self {
        self.options = options;
        self
    }

    pub async fn bind(bind: SocketAddr) -> Result<Self> {
        Self::bind_with_resources(bind, RuntimeResourceCatalog::default()).await
    }

    pub async fn bind_with_resources(
        bind: SocketAddr,
        resources: RuntimeResourceCatalog,
    ) -> Result<Self> {
        Self::bind_with_resources_and_dimensions(bind, resources, [1, 1, 1]).await
    }

    pub async fn bind_with_resources_and_dimensions(
        bind: SocketAddr,
        resources: RuntimeResourceCatalog,
        world_dimensions: [u16; 3],
    ) -> Result<Self> {
        let world_layout = RuntimeWorldLayout::uniform(world_dimensions)?;
        Self::bind_with_resources_and_layout(bind, resources, world_layout).await
    }

    pub async fn bind_with_resources_and_layout(
        bind: SocketAddr,
        resources: RuntimeResourceCatalog,
        world_layout: RuntimeWorldLayout,
    ) -> Result<Self> {
        world_layout.validate()?;
        let listener = TcpListener::bind(bind)
            .await
            .with_context(|| format!("cannot bind runtime listener at {bind}"))?;
        let local_addr = listener.local_addr()?;
        Ok(Self {
            listener,
            local_addr,
            resources: Arc::new(resources),
            world_layout: Arc::new(world_layout),
            options: RuntimeListenerOptions::default(),
        })
    }

    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Accept connections until `shutdown` becomes true, then cancel and join
    /// every owned connection task. Dropping a connection task closes only its
    /// owned socket and causes a matching disconnect event if it was published.
    pub async fn run(
        self,
        events: mpsc::Sender<RuntimeServerEvent>,
        mut shutdown: watch::Receiver<bool>,
        metrics: Arc<ServerConnectionMetrics>,
    ) -> Result<()> {
        let mut tasks = JoinSet::new();
        let mut next_connection = 0_u64;
        tracing::info!(bind = %self.local_addr, "RustyDream booted-world endpoint listening");

        loop {
            tokio::select! {
                biased;
                changed = shutdown.changed() => {
                    match changed {
                        Ok(()) if *shutdown.borrow() => break,
                        Ok(()) => continue,
                        Err(_) => break,
                    }
                }
                accepted = self.listener.accept() => {
                    let (stream, peer) = accepted?;
                    tracing::info!(%peer, "accepted runtime TCP connection");
                    next_connection = next_connection
                        .checked_add(1)
                        .context("runtime connection id exhausted")?;
                    let connection = ConnectionId(next_connection);
                    let registration = ConnectionRegistration::with_rate(connection, peer, events.clone(), self.options.input_rate);
                    let overflow = Arc::clone(&registration.overflow);
                    let resources = Arc::clone(&self.resources);
                    let world_layout = Arc::clone(&self.world_layout);
                    let options = self.options;
                    let task_metrics = Arc::clone(&metrics);
                    let mut task_shutdown = shutdown.clone();
                    metrics.connection_started();
                    let trace = packet_trace_selects(connection).then_some(connection.0);
                    if trace.is_some() {
                        eprintln!("[packet c{}] accepted {peer}", connection.0);
                    }
                    tasks.spawn(PACKET_TRACE.scope(trace, async move {
                        let _guard = RuntimeConnectionTaskGuard(task_metrics);
                        tokio::select! {
                            result = super::handle_connection(stream, peer, Some(registration), resources, world_layout, options) => result,
                            _ = wait_for_shutdown(&mut task_shutdown) => Ok(()),
                            // The world gave up on a client that stopped reading: dropping the handler closes its socket.
                            () = overflow.notified() => Ok(()),
                        }
                    }));
                }
                joined = tasks.join_next(), if !tasks.is_empty() => {
                    log_connection_result(joined);
                }
            }
        }

        // Every task owns exactly one accepted socket. Cancellation drops that
        // socket and its registration guard; joining proves shutdown has no
        // detached connection work left behind.
        tasks.abort_all();
        while let Some(joined) = tasks.join_next().await {
            log_connection_result(Some(joined));
        }
        Ok(())
    }
}

async fn wait_for_shutdown(shutdown: &mut watch::Receiver<bool>) {
    if *shutdown.borrow() {
        return;
    }
    while shutdown.changed().await.is_ok() {
        if *shutdown.borrow() {
            return;
        }
    }
}

fn log_connection_result(joined: Option<Result<Result<()>, tokio::task::JoinError>>) {
    match joined {
        // Also on stderr: a world host (bworld) installs no tracing subscriber, and a connection the server closes on
        // an error is otherwise invisible.
        Some(Ok(Err(error))) => {
            eprintln!("[net] connection failed: {error:#}");
            tracing::warn!(%error, "runtime connection failed")
        }
        Some(Err(error)) if !error.is_cancelled() => {
            eprintln!("[net] connection task failed: {error}");
            tracing::warn!(%error, "runtime connection task failed")
        }
        _ => {}
    }
}

struct RuntimeConnectionTaskGuard(Arc<ServerConnectionMetrics>);

impl Drop for RuntimeConnectionTaskGuard {
    fn drop(&mut self) {
        self.0.connection_completed();
    }
}

/// Lifetime guard threaded through the existing protocol handler.
pub(crate) struct ConnectionRegistration {
    connection: ConnectionId,
    peer: SocketAddr,
    events: mpsc::Sender<RuntimeServerEvent>,
    published: bool,
    outbound: ClientOutbound,
    outbound_receiver: Option<ClientOutboundReceiver>,
    /// Notified when [`ClientOutbound`] overflows: the connection task is cancelled.
    pub(crate) overflow: Arc<tokio::sync::Notify>,
    rate: InputRate,
    /// The token bucket of [`InputRate`]: tokens left and when they were counted.
    tokens: f64,
    counted: std::time::Instant,
    /// Inputs dropped by the flood guard, and when the last drop was reported.
    pub(crate) dropped: u64,
    reported: Option<std::time::Instant>,
}

impl ConnectionRegistration {
    #[cfg(test)]
    fn new(
        connection: ConnectionId,
        peer: SocketAddr,
        events: mpsc::Sender<RuntimeServerEvent>,
    ) -> Self {
        Self::with_rate(connection, peer, events, InputRate::default())
    }

    fn with_rate(
        connection: ConnectionId,
        peer: SocketAddr,
        events: mpsc::Sender<RuntimeServerEvent>,
        rate: InputRate,
    ) -> Self {
        let (outbound, outbound_receiver, overflow) = client_outbound_channel();
        Self {
            connection,
            peer,
            events,
            published: false,
            outbound,
            outbound_receiver: Some(outbound_receiver),
            overflow,
            rate,
            tokens: rate.burst,
            counted: std::time::Instant::now(),
            dropped: 0,
            reported: None,
        }
    }

    /// The flood guard: true when one more input may go to the world. A dropped input is counted and reported at most
    /// once a second (stderr, with the connection's running total).
    fn admit(&mut self) -> bool {
        if self.rate.per_second <= 0.0 {
            return true;
        }
        let now = std::time::Instant::now();
        let refill = now.duration_since(self.counted).as_secs_f64() * self.rate.per_second;
        self.tokens = (self.tokens + refill).min(self.rate.burst);
        self.counted = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            return true;
        }
        self.dropped += 1;
        if self.reported.is_none_or(|r| now.duration_since(r) >= std::time::Duration::from_secs(1)) {
            self.reported = Some(now);
            eprintln!(
                "[net] c{} input flood: dropped {} input(s) so far (limit {}/s, burst {})",
                self.connection.0, self.dropped, self.rate.per_second, self.rate.burst
            );
        }
        false
    }

    pub(crate) fn publish_ready(&mut self, identity: ClientPhaseOneForm5161687) -> Result<()> {
        if self.published {
            return Ok(());
        }
        self.events
            .send(RuntimeServerEvent::InteractiveReady {
                connection: self.connection,
                peer: self.peer,
                identity: Some(identity),
                outbound: self.outbound.clone(),
            })
            .context("world thread stopped before interactive registration")?;
        self.published = true;
        Ok(())
    }

    /// The login point of a world-login bootstrap: the world creates the client now. The connection counts as published
    /// (its disconnect is reported) from here on.
    pub(crate) fn publish_login(&mut self, identity: ClientPhaseOneForm5161687) -> Result<()> {
        anyhow::ensure!(!self.published, "connection already published");
        self.events
            .send(RuntimeServerEvent::ClientLogin {
                connection: self.connection,
                peer: self.peer,
                identity,
                outbound: self.outbound.clone(),
            })
            .context("world thread stopped before client login")?;
        self.published = true;
        Ok(())
    }

    /// Hand a stateless `0x83` query to the world thread; the receiver gets `world/Topic`'s answer.
    pub(crate) fn query_topic(
        &self,
        topic: Vec<u8>,
    ) -> Result<tokio_mpsc::UnboundedReceiver<TopicQueryReply>> {
        let (reply, answer) = tokio_mpsc::unbounded_channel();
        self.events
            .send(RuntimeServerEvent::TopicQuery {
                peer: self.peer,
                topic,
                reply,
            })
            .context("world thread stopped before Topic query")?;
        Ok(answer)
    }

    pub(crate) fn take_outbound_receiver(&mut self) -> ClientOutboundReceiver {
        self.outbound_receiver
            .take()
            .expect("runtime outbound receiver is taken exactly once")
    }

    pub(crate) fn publish_invoke_verb(
        &mut self,
        verb_index: u16,
        arguments: Vec<OwnedClientTypedValue>,
    ) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        if !self.admit() {
            return Ok(());
        }
        self.events
            .send(RuntimeServerEvent::InvokeVerb {
                connection: self.connection,
                verb_index,
                arguments,
            })
            .context("world thread stopped before verb dispatch")
    }

    pub(crate) fn publish_movement(&mut self, direction: u16) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        if !self.admit() {
            return Ok(());
        }
        self.events
            .send(RuntimeServerEvent::Movement {
                connection: self.connection,
                direction,
            })
            .context("world thread stopped before movement dispatch")
    }

    pub(crate) fn publish_topic(&mut self, topic: Vec<u8>) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        if !self.admit() {
            return Ok(());
        }
        self.events
            .send(RuntimeServerEvent::Topic {
                connection: self.connection,
                topic,
            })
            .context("world thread stopped before Topic dispatch")
    }

    pub(crate) fn publish_mouse(
        &mut self,
        operation: u16,
        target: crate::mapfeed::MouseTarget,
        values: Vec<MouseValue>,
    ) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        if !self.admit() {
            return Ok(());
        }
        self.events
            .send(RuntimeServerEvent::Mouse {
                connection: self.connection,
                operation,
                target,
                values,
            })
            .context("send mouse command to world")?;
        Ok(())
    }

    /// A winget answer. Not counted by the flood guard: dropping one would leave the asking proc parked; the world ignores an
    /// answer it did not ask for.
    pub(crate) fn publish_winget_reply(&mut self, value: Vec<u8>) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        self.events
            .send(RuntimeServerEvent::WingetReply { connection: self.connection, value })
            .context("world thread stopped before winget reply dispatch")
    }

    pub(crate) fn publish_prompt_reply(
        &mut self,
        prompt_id: u32,
        value: OwnedClientTypedValue,
    ) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        if !self.admit() {
            return Ok(());
        }
        self.events
            .send(RuntimeServerEvent::PromptReply {
                connection: self.connection,
                prompt_id,
                value,
            })
            .context("world thread stopped before prompt reply dispatch")
    }

    pub(crate) fn publish_alert_reply(&mut self, prompt_id: u32, button: Vec<u8>) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        if !self.admit() {
            return Ok(());
        }
        self.events
            .send(RuntimeServerEvent::AlertReply {
                connection: self.connection,
                prompt_id,
                button,
            })
            .context("world thread stopped before alert reply dispatch")
    }
}

impl Drop for ConnectionRegistration {
    fn drop(&mut self) {
        if self.published {
            let _ = self
                .events
                .send(RuntimeServerEvent::InteractiveDisconnected {
                    connection: self.connection,
                    peer: self.peer,
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{net::Ipv4Addr, time::Duration};

    use rustydream_protocol::query::{encode_topic_request, encode_topic_text_response};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
    };

    use super::*;

    #[tokio::test]
    async fn topic_is_stateless_and_shutdown_joins_owned_connections() {
        let listener = RuntimeListener::bind((Ipv4Addr::LOCALHOST, 0).into())
            .await
            .unwrap();
        let address = listener.local_addr();
        let (events_tx, events_rx) = mpsc::channel();
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let metrics = Arc::new(ServerConnectionMetrics::default());
        let task_metrics = Arc::clone(&metrics);
        let server = tokio::spawn(listener.run(events_tx, shutdown_rx, task_metrics));

        let mut topic = TcpStream::connect(address).await.unwrap();
        topic
            .write_all(&encode_topic_request("status").unwrap())
            .await
            .unwrap();
        // The query reaches the world as a query, never as a client, and its answer is the reply.
        let event = tokio::task::spawn_blocking(move || {
            let event = events_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            (event, events_rx)
        })
        .await
        .unwrap();
        let (event, events_rx) = event;
        match event {
            RuntimeServerEvent::TopicQuery { topic: text, reply, .. } => {
                assert_eq!(text, b"?status");
                reply
                    .send(TopicQueryReply::Text(b"name=world".to_vec()))
                    .unwrap();
            }
            other => panic!("Topic query became {other:?}"),
        }
        let mut answer = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), topic.read_to_end(&mut answer))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(answer, encode_topic_text_response("name=world").unwrap());
        assert!(events_rx.try_recv().is_err(), "Topic became a DM client");

        // This idle socket proves shutdown cancels a handler blocked on input.
        let _idle = TcpStream::connect(address).await.unwrap();
        shutdown_tx.send(true).unwrap();
        tokio::time::timeout(Duration::from_secs(1), server)
            .await
            .expect("listener did not stop")
            .unwrap()
            .unwrap();
        assert_eq!(metrics.snapshot().0, 0);
    }

    #[test]
    fn publication_has_exactly_one_matching_disconnect() {
        let (events, receiver) = mpsc::channel();
        let peer = "127.0.0.1:1234".parse().unwrap();
        let mut registration = ConnectionRegistration::new(ConnectionId(9), peer, events);
        let identity = ClientPhaseOneForm5161687::NonGuest(
            rustydream_protocol::initialization::ClientPhaseOnePayload5161687 {
                opaque_prefix: [0; 23],
                world_scoped_word: 0,
                persistent_client_token: [0; 16],
                opaque_post_token: 0x47,
                identity_form: 0x16,
                opaque_trailer: [0; 5],
            },
        );
        registration.publish_ready(identity).unwrap();
        registration.publish_ready(identity).unwrap();
        drop(registration);
        let events = receiver.into_iter().collect::<Vec<_>>();
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            RuntimeServerEvent::InteractiveReady {
                connection: ConnectionId(9),
                peer: actual_peer,
                identity: Some(actual_identity),
                ..
            } if *actual_peer == peer && *actual_identity == identity
        ));
        assert!(matches!(
            events[1],
            RuntimeServerEvent::InteractiveDisconnected {
                connection: ConnectionId(9),
                peer: actual_peer,
            } if actual_peer == peer
        ));
    }
}
