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
    BrowseResource {
        logical_path: String,
        filename: String,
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeLoginMob {
    /// The mob's appearance (its `id` is the world's appearance id).
    pub appearance: RuntimeAppearance,
    /// The verbs the client has (indices registered with `RegisterVerb` before `LoginComplete`), carried in the mob
    /// appearance's verb section.
    pub verb_indices: Vec<u16>,
}

/// How a listener serves its connections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
}

/// The world's answer to a stateless `0x83` query: what `world/Topic` returned. A null (or any value that is neither text nor
/// a number) closes the query without a reply: no DreamDaemon capture of the null reply form is retained.
#[derive(Clone, Debug, PartialEq)]
pub enum TopicQueryReply {
    Text(Vec<u8>),
    Number(f32),
    Null,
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
        outbound: tokio_mpsc::UnboundedSender<RuntimeServerCommand>,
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
        outbound: tokio_mpsc::UnboundedSender<RuntimeServerCommand>,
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
                    let registration = ConnectionRegistration::new(connection, peer, events.clone());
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
        Some(Ok(Err(error))) => tracing::warn!(%error, "runtime connection failed"),
        Some(Err(error)) if !error.is_cancelled() => {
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
    outbound: tokio_mpsc::UnboundedSender<RuntimeServerCommand>,
    outbound_receiver: Option<tokio_mpsc::UnboundedReceiver<RuntimeServerCommand>>,
}

impl ConnectionRegistration {
    fn new(
        connection: ConnectionId,
        peer: SocketAddr,
        events: mpsc::Sender<RuntimeServerEvent>,
    ) -> Self {
        let (outbound, outbound_receiver) = tokio_mpsc::unbounded_channel();
        Self {
            connection,
            peer,
            events,
            published: false,
            outbound,
            outbound_receiver: Some(outbound_receiver),
        }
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

    pub(crate) fn take_outbound_receiver(
        &mut self,
    ) -> tokio_mpsc::UnboundedReceiver<RuntimeServerCommand> {
        self.outbound_receiver
            .take()
            .expect("runtime outbound receiver is taken exactly once")
    }

    pub(crate) fn publish_invoke_verb(
        &self,
        verb_index: u16,
        arguments: Vec<OwnedClientTypedValue>,
    ) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        self.events
            .send(RuntimeServerEvent::InvokeVerb {
                connection: self.connection,
                verb_index,
                arguments,
            })
            .context("world thread stopped before verb dispatch")
    }

    pub(crate) fn publish_movement(&self, direction: u16) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        self.events
            .send(RuntimeServerEvent::Movement {
                connection: self.connection,
                direction,
            })
            .context("world thread stopped before movement dispatch")
    }

    pub(crate) fn publish_topic(&self, topic: Vec<u8>) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        self.events
            .send(RuntimeServerEvent::Topic {
                connection: self.connection,
                topic,
            })
            .context("world thread stopped before Topic dispatch")
    }

    pub(crate) fn publish_prompt_reply(
        &self,
        prompt_id: u32,
        value: OwnedClientTypedValue,
    ) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
        self.events
            .send(RuntimeServerEvent::PromptReply {
                connection: self.connection,
                prompt_id,
                value,
            })
            .context("world thread stopped before prompt reply dispatch")
    }

    pub(crate) fn publish_alert_reply(&self, prompt_id: u32, button: Vec<u8>) -> Result<()> {
        anyhow::ensure!(self.published, "connection is not published to the world");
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
