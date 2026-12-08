//! Runtime boundary between a booted ECS world and the managed network host.
//!
//! Transport registration and DM identity are intentionally separate. The
//! current protocol layer can prove that an interactive connection completed
//! initialization, but it cannot map the opaque 516.1687 identity proof to a
//! BYOND key. An account service may call [`LiveWorldCoordinator::authenticate`]
//! later; inventing a ckey from a socket address would corrupt DM semantics.

use std::{
    collections::{BTreeMap, BTreeSet},
    net::SocketAddr,
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError},
    },
};

use rustydream_ecs::{AtomAppearanceSnapshot, DmOutputEvent, DmOutputTarget, DmUiEvent, DmValue};
use rustydream_protocol::{
    initialization::ClientPhaseOneForm5161687,
    packet::FixedVerbArgumentDescriptor,
    typed_value::{
        ClientCidNamespace, ClientReferenceClassMask, ClientReferenceKey,
        ClientReferenceObjectClass, ClientReferenceRegistry, ClientTypedValueSemantic,
        OwnedClientTypedValue,
    },
};

use rustydream_ir::{Constant, Program};
use rustydream_server::{
    RuntimeAppearance, RuntimeAppearanceKind,
    client_lifecycle::{
        ClientLifecycle, ClientLifecycleEffect, ClientLifecycleError, ConnectionId, LoginState,
        RuntimeEntityId, WorldReadiness,
    },
    runtime_listener::{RuntimeServerCommand, RuntimeServerEvent, TopicQueryReply},
};

use crate::world_thread::{BridgeProgress, ClientBuiltins, WorldThreadBridge, WorldThreadRuntime};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientRuntimeEntrypoints {
    pub client_type: u32,
    /// Value of `/world.mob`. BYOND constructs one of these and assigns it to
    /// `client.mob` before invoking `/client/New()`.
    pub initial_mob_type: Option<u32>,
    pub initial_mob_initializer: Option<u32>,
    pub initial_mob_new: Option<u32>,
    pub client_initializer: Option<u32>,
    pub client_new: Option<u32>,
    pub client_move: Option<u32>,
    pub client_topic: Option<u32>,
    pub mob_login: Option<u32>,
    pub mob_logout: Option<u32>,
}

impl ClientRuntimeEntrypoints {
    pub fn resolve(program: &Program) -> Result<Self, LiveWorldError> {
        let client = program
            .types
            .iter()
            .find(|ty| ty.path == "/client")
            .ok_or(LiveWorldError::MissingClientType)?;
        let client_type = client.id.ok_or(LiveWorldError::ClientTypeHasNoId)?;
        let mob_type = program
            .types
            .iter()
            .find(|ty| ty.path == "/world")
            .and_then(|world| world.variables.get("mob"))
            .and_then(|value| match value {
                Constant::TypeId(id) => Some(*id),
                Constant::TypePath(path) => program
                    .types
                    .iter()
                    .find(|ty| ty.path == *path)
                    .and_then(|ty| ty.id),
                _ => None,
            });
        Ok(Self {
            client_type,
            initial_mob_type: mob_type,
            initial_mob_initializer: mob_type.and_then(|id| resolve_type_initializer(program, id)),
            initial_mob_new: mob_type.and_then(|id| resolve_type_proc(program, id, "New")),
            client_initializer: resolve_type_initializer(program, client_type),
            client_new: resolve_type_proc(program, client_type, "New"),
            client_move: resolve_type_proc(program, client_type, "Move"),
            client_topic: resolve_type_proc(program, client_type, "Topic"),
            mob_login: mob_type.and_then(|id| resolve_type_proc(program, id, "Login")),
            mob_logout: mob_type.and_then(|id| resolve_type_proc(program, id, "Logout")),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportConnection {
    pub connection: ConnectionId,
    pub peer: SocketAddr,
    pub authenticated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LiveWorldError {
    #[error("compiled program has no /client type")]
    MissingClientType,
    #[error("/client has no type id")]
    ClientTypeHasNoId,
    #[error("transport connection {0:?} is already registered")]
    DuplicateTransport(ConnectionId),
    #[error("transport connection {0:?} is not registered")]
    UnknownTransport(ConnectionId),
    #[error("transport connection {0:?} is already authenticated")]
    AlreadyAuthenticated(ConnectionId),
    #[error("identity provider rejected transport {connection:?}: {message}")]
    IdentityProvider {
        connection: ConnectionId,
        message: String,
    },
    #[error("invalid client command on {connection:?}: {message}")]
    InvalidClientCommand {
        connection: ConnectionId,
        message: String,
    },
    #[error(transparent)]
    Lifecycle(#[from] ClientLifecycleError),
}

/// Account authority boundary for strictly decoded protocol evidence. A
/// provider returning `Some(ckey)` asserts that it has validated and mapped
/// the opaque service proof; returning `None` leaves the transport connected
/// but unauthenticated and therefore allocates no DM `/client`.
pub trait ClientIdentityProvider: Send + Sync + 'static {
    fn resolve_ckey(&self, identity: &ClientPhaseOneForm5161687) -> Result<Option<String>, String>;
}

#[derive(Default)]
struct NoClientIdentityProvider;

impl ClientIdentityProvider for NoClientIdentityProvider {
    fn resolve_ckey(
        &self,
        _identity: &ClientPhaseOneForm5161687,
    ) -> Result<Option<String>, String> {
        Ok(None)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveWorldProgress {
    pub bridge: BridgeProgress,
    pub network_errors: Vec<String>,
    pub background_failures: Vec<String>,
    pub runtime_errors: Vec<String>,
}

impl LiveWorldProgress {
    fn merge_bridge(&mut self, mut bridge: BridgeProgress) {
        self.bridge.completed.append(&mut bridge.completed);
        self.bridge.failures.append(&mut bridge.failures);
    }
}

/// Owns network-visible connection state and the DM client work queue. All
/// methods accepting a runtime must be called on the one ECS world thread.
pub struct LiveWorldCoordinator {
    lifecycle: ClientLifecycle,
    bridge: WorldThreadBridge,
    transports: BTreeMap<ConnectionId, TransportConnection>,
    outbound: BTreeMap<ConnectionId, rustydream_server::runtime_listener::ClientOutbound>,
    registered_verbs: BTreeMap<ConnectionId, Vec<RegisteredVerb>>,
    client_references: BTreeMap<ConnectionId, ClientReferenceRegistry<bevy_ecs::entity::Entity>>,
    client_move: Option<u32>,
    client_topic: Option<u32>,
    pending_prompt_owners: BTreeMap<u32, (ConnectionId, u32)>,
    identity_provider: Arc<dyn ClientIdentityProvider>,
}

#[derive(Clone, Debug)]
struct RegisteredVerb {
    procedure: u32,
    argument_types: Vec<u32>,
    source: VerbSource,
}

#[derive(Clone, Copy, Debug)]
enum VerbSource {
    Client,
    Mob,
}

impl LiveWorldCoordinator {
    pub fn from_program(program: &Program) -> Result<Self, LiveWorldError> {
        Self::with_lifecycle(
            ClientRuntimeEntrypoints::resolve(program)?,
            ClientLifecycle::default(),
        )
    }

    pub fn new(entrypoints: ClientRuntimeEntrypoints) -> Result<Self, LiveWorldError> {
        Self::with_lifecycle(entrypoints, ClientLifecycle::default())
    }

    pub fn with_lifecycle(
        entrypoints: ClientRuntimeEntrypoints,
        lifecycle: ClientLifecycle,
    ) -> Result<Self, LiveWorldError> {
        Self::with_lifecycle_and_identity_provider(
            entrypoints,
            lifecycle,
            Arc::new(NoClientIdentityProvider),
        )
    }

    pub fn with_lifecycle_and_identity_provider(
        entrypoints: ClientRuntimeEntrypoints,
        lifecycle: ClientLifecycle,
        identity_provider: Arc<dyn ClientIdentityProvider>,
    ) -> Result<Self, LiveWorldError> {
        let mut bridge = WorldThreadBridge::with_optional_lifecycle(
            entrypoints.client_type,
            entrypoints.client_initializer,
            entrypoints.client_new,
            entrypoints.mob_login,
            entrypoints.mob_logout,
        );
        bridge.set_initial_mob_entrypoints(
            entrypoints.initial_mob_type,
            entrypoints.initial_mob_initializer,
            entrypoints.initial_mob_new,
        );
        Ok(Self {
            lifecycle,
            bridge,
            transports: BTreeMap::new(),
            outbound: BTreeMap::new(),
            registered_verbs: BTreeMap::new(),
            client_references: BTreeMap::new(),
            client_move: entrypoints.client_move,
            client_topic: entrypoints.client_topic,
            pending_prompt_owners: BTreeMap::new(),
            identity_provider,
        })
    }

    pub fn lifecycle(&self) -> &ClientLifecycle {
        &self.lifecycle
    }

    pub fn lifecycle_mut(&mut self) -> &mut ClientLifecycle {
        &mut self.lifecycle
    }

    pub fn connections(&self) -> impl ExactSizeIterator<Item = &TransportConnection> {
        self.transports.values()
    }

    pub fn is_idle(&self) -> bool {
        self.bridge.is_idle()
    }

    /// Apply the effects returned by `BootStatus::Ready`. Keeping this explicit
    /// prevents network publication from racing world.New completion.
    pub fn publish_boot_ready(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        effects: Vec<ClientLifecycleEffect>,
    ) -> BridgeProgress {
        debug_assert_eq!(self.lifecycle.readiness(), WorldReadiness::Ready);
        self.bridge
            .apply_effects(runtime, &mut self.lifecycle, effects)
    }

    pub fn register_transport(
        &mut self,
        connection: ConnectionId,
        peer: SocketAddr,
    ) -> Result<(), LiveWorldError> {
        if self.lifecycle.readiness() == WorldReadiness::ShuttingDown {
            return Err(LiveWorldError::Lifecycle(
                ClientLifecycleError::WorldShuttingDown,
            ));
        }
        if self.transports.contains_key(&connection) {
            return Err(LiveWorldError::DuplicateTransport(connection));
        }
        self.transports.insert(
            connection,
            TransportConnection {
                connection,
                peer,
                authenticated: false,
            },
        );
        Ok(())
    }

    /// Attach a caller-verified BYOND key to a transport. This is the sole path
    /// that allocates `/client`; the network listener never fabricates keys.
    pub fn authenticate(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        connection: ConnectionId,
        ckey: impl Into<String>,
    ) -> Result<BridgeProgress, LiveWorldError> {
        let transport = self
            .transports
            .get(&connection)
            .ok_or(LiveWorldError::UnknownTransport(connection))?;
        if transport.authenticated {
            return Err(LiveWorldError::AlreadyAuthenticated(connection));
        }
        let ckey = ckey.into();
        self.bridge.set_client_builtins(
            connection,
            ClientBuiltins {
                key: ckey.clone(),
                address: transport.peer.ip().to_string(),
                // The current interactive protocol implementation is pinned
                // to this decoded wire version/build.
                version: 516,
                build: 1687,
            },
        );
        let effects = self.lifecycle.connect(connection, ckey)?;
        self.transports
            .get_mut(&connection)
            .expect("validated transport remains registered")
            .authenticated = true;
        Ok(self
            .bridge
            .apply_effects(runtime, &mut self.lifecycle, effects))
    }

    pub fn handle_network_event(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        event: RuntimeServerEvent,
    ) -> Result<BridgeProgress, LiveWorldError> {
        match event {
            // The ECS runtime has no world/Topic bridge: it answers the canned status the
            // research endpoint gives.
            RuntimeServerEvent::TopicQuery { topic, reply, .. } => {
                let answer = if topic == b"?ping" {
                    TopicQueryReply::Number(1.0)
                } else {
                    TopicQueryReply::Text(b"name=RustyDream&players=0&prototype=topic".to_vec())
                };
                let _ = reply.send(answer);
                Ok(BridgeProgress::default())
            }
            // Only bworld's listener enables the world-login bootstrap (`RuntimeListenerOptions::world_login`); this
            // bridge's listener publishes connections at readiness instead, so the event never reaches it.
            RuntimeServerEvent::ClientLogin { outbound, .. } => {
                let _ = outbound.send(RuntimeServerCommand::LoginRefused);
                Ok(BridgeProgress::default())
            }
            // Mouse commands and winget answers are published only on a world-login connection (bworld's listener); this
            // bridge routes neither.
            RuntimeServerEvent::Mouse { .. } | RuntimeServerEvent::WingetReply { .. } => Ok(BridgeProgress::default()),
            RuntimeServerEvent::InteractiveReady {
                connection,
                peer,
                identity,
                outbound,
            } => {
                self.register_transport(connection, peer)?;
                self.outbound.insert(connection, outbound);
                let Some(identity) = identity else {
                    return Ok(BridgeProgress::default());
                };
                let ckey = self
                    .identity_provider
                    .resolve_ckey(&identity)
                    .map_err(|message| LiveWorldError::IdentityProvider {
                        connection,
                        message,
                    })?;
                match ckey {
                    Some(ckey) => self.authenticate(runtime, connection, ckey),
                    None => Ok(BridgeProgress::default()),
                }
            }
            RuntimeServerEvent::InteractiveDisconnected {
                connection,
                peer: _,
            } => {
                let transport = self
                    .transports
                    .remove(&connection)
                    .ok_or(LiveWorldError::UnknownTransport(connection))?;
                self.outbound.remove(&connection);
                self.registered_verbs.remove(&connection);
                self.client_references.remove(&connection);
                let prompts = self
                    .pending_prompt_owners
                    .iter()
                    .filter_map(|(&prompt_id, &(owner, _))| {
                        (owner == connection).then_some(prompt_id)
                    })
                    .collect::<Vec<_>>();
                for prompt_id in prompts {
                    self.pending_prompt_owners.remove(&prompt_id);
                    runtime
                        .resume_prompt(prompt_id, DmValue::Null)
                        .map_err(|message| LiveWorldError::InvalidClientCommand {
                            connection,
                            message,
                        })?;
                }
                if !transport.authenticated {
                    return Ok(BridgeProgress::default());
                }
                let effects = self.lifecycle.disconnect(connection)?;
                Ok(self
                    .bridge
                    .apply_effects(runtime, &mut self.lifecycle, effects))
            }
            RuntimeServerEvent::InvokeVerb {
                connection,
                verb_index,
                arguments,
            } => {
                let transport = self
                    .transports
                    .get(&connection)
                    .ok_or(LiveWorldError::UnknownTransport(connection))?;
                if !transport.authenticated {
                    return Err(LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "unauthenticated verb invocation".into(),
                    });
                }
                let verb = self
                    .registered_verbs
                    .get(&connection)
                    .and_then(|verbs| verbs.get(usize::from(verb_index)))
                    .cloned()
                    .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                        connection,
                        message: format!("unregistered verb index {verb_index}"),
                    })?;
                if arguments.len() != verb.argument_types.len() {
                    return Err(LiveWorldError::InvalidClientCommand {
                        connection,
                        message: format!(
                            "verb index {verb_index} expected {} arguments, received {}",
                            verb.argument_types.len(),
                            arguments.len()
                        ),
                    });
                }
                let arguments = arguments
                    .into_iter()
                    .zip(verb.argument_types.iter().copied())
                    .enumerate()
                    .map(|(index, (value, expected))| {
                        convert_verb_argument(
                            value,
                            expected,
                            self.client_references.get(&connection),
                        )
                        .map_err(|message| {
                            LiveWorldError::InvalidClientCommand {
                                connection,
                                message: format!("verb argument {index}: {message}"),
                            }
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let session = self.lifecycle.session(connection).ok_or_else(|| {
                    LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "verb invocation has no client session".into(),
                    }
                })?;
                let client =
                    session
                        .client
                        .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                            connection,
                            message: "verb invocation has no client".into(),
                        })?;
                let mob = session
                    .mob
                    .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "verb invocation has no mob".into(),
                    })?;
                let source = match verb.source {
                    VerbSource::Client => client,
                    VerbSource::Mob => mob,
                };
                Ok(self.bridge.invoke_with_usr(
                    runtime,
                    connection,
                    verb.procedure,
                    bevy_ecs::entity::Entity::from_bits(source.0),
                    bevy_ecs::entity::Entity::from_bits(mob.0),
                    arguments,
                ))
            }
            RuntimeServerEvent::Movement {
                connection,
                direction,
            } => {
                let transport = self
                    .transports
                    .get(&connection)
                    .ok_or(LiveWorldError::UnknownTransport(connection))?;
                if !transport.authenticated {
                    return Err(LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "unauthenticated movement command".into(),
                    });
                }
                if direction == 0 || direction & !0x0f != 0 {
                    return Err(LiveWorldError::InvalidClientCommand {
                        connection,
                        message: format!("invalid movement direction {direction:#06x}"),
                    });
                }
                let session = self.lifecycle.session(connection).ok_or_else(|| {
                    LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "movement command has no client session".into(),
                    }
                })?;
                let client =
                    session
                        .client
                        .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                            connection,
                            message: "movement command has no client".into(),
                        })?;
                let mob = session
                    .mob
                    .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "movement command has no mob".into(),
                    })?;
                let procedure =
                    self.client_move
                        .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                            connection,
                            message: "/client/Move is not compiled".into(),
                        })?;
                let mob = bevy_ecs::entity::Entity::from_bits(mob.0);
                let destination =
                    runtime
                        .step_from(mob, i32::from(direction))
                        .map_err(|message| LiveWorldError::InvalidClientCommand {
                            connection,
                            message,
                        })?;
                Ok(self.bridge.invoke_with_usr(
                    runtime,
                    connection,
                    procedure,
                    bevy_ecs::entity::Entity::from_bits(client.0),
                    mob,
                    vec![destination, DmValue::Number(f64::from(direction))],
                ))
            }
            RuntimeServerEvent::Topic { connection, topic } => {
                let transport = self
                    .transports
                    .get(&connection)
                    .ok_or(LiveWorldError::UnknownTransport(connection))?;
                if !transport.authenticated {
                    return Err(LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "unauthenticated Topic command".into(),
                    });
                }
                let session = self.lifecycle.session(connection).ok_or_else(|| {
                    LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "Topic command has no client session".into(),
                    }
                })?;
                let client =
                    session
                        .client
                        .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                            connection,
                            message: "Topic command has no client".into(),
                        })?;
                let mob = session
                    .mob
                    .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "Topic command has no mob".into(),
                    })?;
                let procedure =
                    self.client_topic
                        .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                            connection,
                            message: "/client/Topic is not compiled".into(),
                        })?;
                let href =
                    String::from_utf8(topic).map_err(|_| LiveWorldError::InvalidClientCommand {
                        connection,
                        message: "Topic href is not valid UTF-8".into(),
                    })?;
                let href = href.strip_prefix('?').unwrap_or(&href).to_owned();
                let href_list = parse_href_list(&href).map_err(|message| {
                    LiveWorldError::InvalidClientCommand {
                        connection,
                        message,
                    }
                })?;
                Ok(self.bridge.invoke_with_usr(
                    runtime,
                    connection,
                    procedure,
                    bevy_ecs::entity::Entity::from_bits(client.0),
                    bevy_ecs::entity::Entity::from_bits(mob.0),
                    vec![DmValue::String(href), href_list, DmValue::Null],
                ))
            }
            RuntimeServerEvent::PromptReply {
                connection,
                prompt_id,
                value,
            } => {
                let (owner, type_mask) = self
                    .pending_prompt_owners
                    .get(&prompt_id)
                    .copied()
                    .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                        connection,
                        message: format!("unknown prompt id {prompt_id}"),
                    })?;
                if owner != connection {
                    return Err(LiveWorldError::InvalidClientCommand {
                        connection,
                        message: format!("prompt {prompt_id} belongs to another connection"),
                    });
                }
                let value =
                    convert_prompt_reply(value, type_mask, self.client_references.get(&connection))
                        .map_err(|message| LiveWorldError::InvalidClientCommand {
                            connection,
                            message,
                        })?;
                runtime.resume_prompt(prompt_id, value).map_err(|message| {
                    LiveWorldError::InvalidClientCommand {
                        connection,
                        message,
                    }
                })?;
                self.pending_prompt_owners.remove(&prompt_id);
                Ok(BridgeProgress::default())
            }
            RuntimeServerEvent::AlertReply {
                connection,
                prompt_id,
                button,
            } => {
                let (owner, _) = self
                    .pending_prompt_owners
                    .get(&prompt_id)
                    .copied()
                    .ok_or_else(|| LiveWorldError::InvalidClientCommand {
                        connection,
                        message: format!("unknown alert id {prompt_id}"),
                    })?;
                if owner != connection {
                    return Err(LiveWorldError::InvalidClientCommand {
                        connection,
                        message: format!("alert {prompt_id} belongs to another connection"),
                    });
                }
                let value = if button.is_empty() {
                    DmValue::Null
                } else {
                    DmValue::String(String::from_utf8(button).map_err(|_| {
                        LiveWorldError::InvalidClientCommand {
                            connection,
                            message: "alert button is not valid UTF-8".into(),
                        }
                    })?)
                };
                runtime.resume_prompt(prompt_id, value).map_err(|message| {
                    LiveWorldError::InvalidClientCommand {
                        connection,
                        message,
                    }
                })?;
                self.pending_prompt_owners.remove(&prompt_id);
                Ok(BridgeProgress::default())
            }
        }
    }

    /// Drain network notifications and advance the MIR scheduler once. This is
    /// intentionally nonblocking so it can be called at the world's tick rate.
    pub fn pump(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        events: &Receiver<RuntimeServerEvent>,
    ) -> LiveWorldProgress {
        let mut progress = LiveWorldProgress::default();
        loop {
            match events.try_recv() {
                Ok(event) => match self.handle_network_event(runtime, event) {
                    Ok(bridge) => progress.merge_bridge(bridge),
                    Err(error) => progress.network_errors.push(error.to_string()),
                },
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        let bridge = self.bridge.pump(runtime, &mut self.lifecycle);
        let client_mobs: Vec<_> = bridge
            .completed
            .iter()
            .filter_map(|work| match work {
                crate::world_thread::BridgeWork::ClientMobAssociated { connection, .. } => {
                    Some(*connection)
                }
                _ => None,
            })
            .collect();
        let created_clients: Vec<_> = bridge
            .completed
            .iter()
            .filter_map(|work| match work {
                crate::world_thread::BridgeWork::ClientCreated { connection, .. } => {
                    Some(*connection)
                }
                _ => None,
            })
            .collect();
        let logged_in: Vec<_> = bridge
            .completed
            .iter()
            .filter_map(|work| match work {
                crate::world_thread::BridgeWork::Login { connection } => Some(*connection),
                _ => None,
            })
            .collect();
        progress.merge_bridge(bridge);
        for connection in client_mobs {
            self.register_client_reference(connection, &mut progress);
            if self
                .lifecycle
                .session(connection)
                .is_some_and(|session| session.state == LoginState::Ready)
            {
                self.register_client_verbs(runtime, connection, &mut progress);
            }
            self.publish_client_mob_appearance(runtime, connection, false, &mut progress);
        }
        for connection in created_clients {
            // Client.New may associate client.mob while its constructor is
            // still suspended. DreamDaemon commits 0x0071 only once New has
            // returned, immediately before entering /client/Login(). Login
            // can synchronously browse() the lobby, so this boundary matters.
            self.publish_client_mob_appearance(runtime, connection, true, &mut progress);
        }
        for connection in logged_in {
            if !self.client_references.contains_key(&connection) {
                self.register_client_reference(connection, &mut progress);
            }
            self.register_client_verbs(runtime, connection, &mut progress);
            // The association boundary already committed 0x0071. Refresh the
            // post-Login appearance and verbs without publishing a duplicate
            // client-mob reference.
            self.publish_client_mob_appearance(runtime, connection, false, &mut progress);
        }
        self.reconcile_client_mobs(runtime, &mut progress);
        self.route_runtime_events(runtime, &mut progress);
        progress
            .background_failures
            .extend(runtime.drain_background_failures());
        progress
            .runtime_errors
            .extend(runtime.drain_runtime_errors());
        progress
    }

    fn reconcile_client_mobs(
        &mut self,
        runtime: &impl WorldThreadRuntime,
        progress: &mut LiveWorldProgress,
    ) {
        let sessions = self
            .transports
            .values()
            .filter(|transport| transport.authenticated)
            .filter_map(|transport| {
                self.lifecycle
                    .session(transport.connection)
                    .and_then(|session| {
                        session
                            .client
                            .map(|client| (transport.connection, client, session.mob))
                    })
            })
            .collect::<Vec<_>>();
        for (connection, client, previous) in sessions {
            let current =
                match runtime.load_field(bevy_ecs::entity::Entity::from_bits(client.0), "mob") {
                    Ok(DmValue::Entity(mob)) => Some(RuntimeEntityId(mob.to_bits())),
                    Ok(DmValue::Null) => None,
                    Ok(value) => {
                        progress.network_errors.push(format!(
                            "client.mob for {connection:?} has non-entity value {value:?}"
                        ));
                        continue;
                    }
                    Err(error) => {
                        progress.network_errors.push(format!(
                            "failed to inspect client.mob for {connection:?}: {error}"
                        ));
                        continue;
                    }
                };
            if current == previous {
                continue;
            }
            if let Err(error) = self.lifecycle.associate_mob(connection, current) {
                progress.network_errors.push(format!(
                    "failed to reconcile client.mob for {connection:?}: {error}"
                ));
                continue;
            }
            self.client_references.remove(&connection);
            self.registered_verbs.remove(&connection);
            if current.is_some() {
                self.register_client_reference(connection, progress);
                if self
                    .lifecycle
                    .session(connection)
                    .is_some_and(|session| session.state == LoginState::Ready)
                {
                    self.register_client_verbs(runtime, connection, progress);
                }
                self.publish_client_mob_appearance(runtime, connection, true, progress);
            }
        }
    }

    /// Detach every remaining client and prevent future authentication. The
    /// caller continues pumping until [`Self::is_idle`] so Logout/Del work (once
    /// configured) gets a chance to complete before the ECS world is dropped.
    pub fn begin_shutdown(&mut self, runtime: &mut impl WorldThreadRuntime) -> BridgeProgress {
        self.transports.clear();
        self.outbound.clear();
        self.registered_verbs.clear();
        let effects = self.lifecycle.shutdown();
        let mut progress = self
            .bridge
            .apply_effects(runtime, &mut self.lifecycle, effects);
        let mut cancelled = self.bridge.cancel_queued_clients(runtime);
        progress.completed.append(&mut cancelled.completed);
        progress.failures.append(&mut cancelled.failures);
        progress
    }

    fn route_runtime_events(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        progress: &mut LiveWorldProgress,
    ) {
        for event in runtime.drain_output_events() {
            self.route_output_event(runtime, event, progress);
        }
        for event in runtime.drain_ui_events() {
            self.route_ui_event(runtime, event, progress);
        }
    }

    fn register_client_reference(
        &mut self,
        connection: ConnectionId,
        progress: &mut LiveWorldProgress,
    ) {
        let Some(session) = self.lifecycle.session(connection) else {
            progress.network_errors.push(format!(
                "login completed without a session for {connection:?}"
            ));
            return;
        };
        let Some(mob) = session.mob else {
            progress
                .network_errors
                .push(format!("login completed without a mob for {connection:?}"));
            return;
        };
        // The bootstrap's AppearanceAssignment(ClientMob) populates the
        // stock client's table-A CID at index zero. Bind only that proven
        // client-visible entry here; ordinary atoms are registered later as
        // their lifecycle/appearance records are published.
        let mob_entity = bevy_ecs::entity::Entity::from_bits(mob.0);
        let mut references = ClientReferenceRegistry::default();
        if let Err(error) = references.register(
            ClientReferenceKey {
                kind: ClientCidNamespace::TableA as u8,
                index: 0,
            },
            ClientReferenceObjectClass::Mob,
            mob_entity,
        ) {
            progress.network_errors.push(format!(
                "failed to register client mob reference for {connection:?}: {error:?}"
            ));
            return;
        }
        self.client_references.insert(connection, references);
    }

    fn register_client_verbs(
        &mut self,
        runtime: &impl WorldThreadRuntime,
        connection: ConnectionId,
        progress: &mut LiveWorldProgress,
    ) {
        let Some(session) = self.lifecycle.session(connection) else {
            progress.network_errors.push(format!(
                "login completed without a session for {connection:?}"
            ));
            return;
        };
        let Some(client) = session.client else {
            progress.network_errors.push(format!(
                "login completed without a client for {connection:?}"
            ));
            return;
        };
        let Some(mob) = session.mob else {
            progress
                .network_errors
                .push(format!("login completed without a mob for {connection:?}"));
            return;
        };
        let mut verbs = Vec::new();
        let mut seen = BTreeSet::new();
        for (entity, source) in [(client, VerbSource::Client), (mob, VerbSource::Mob)] {
            match runtime.entity_verbs(bevy_ecs::entity::Entity::from_bits(entity.0)) {
                Ok(entity_verbs) => verbs.extend(
                    entity_verbs
                        .into_iter()
                        .filter_map(|verb| seen.insert(verb.procedure).then_some((verb, source))),
                ),
                Err(error) => {
                    progress.network_errors.push(error);
                    return;
                }
            }
        }
        let Some(sender) = self.outbound.get(&connection) else {
            progress
                .network_errors
                .push(format!("no outbound channel for {connection:?}"));
            return;
        };
        let mut procedures = Vec::new();
        let mut stat_panel_verbs = Vec::new();
        for (verb, source) in verbs {
            let Some(arguments) = verb
                .argument_types
                .iter()
                .copied()
                .map(verb_argument_descriptor)
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            if arguments.len() != verb.argument_count || arguments.len() > 16 {
                continue;
            }
            let Ok(index) = u16::try_from(procedures.len()) else {
                progress
                    .network_errors
                    .push(format!("too many verbs for {connection:?}"));
                break;
            };
            if verb.attributes & (1 << 3) == 0 && !verb.category.is_empty() {
                stat_panel_verbs.push((
                    verb.category.clone(),
                    verb.name.clone(),
                    verb.description.clone(),
                ));
            }
            if sender
                .send(RuntimeServerCommand::RegisterVerb {
                    index,
                    name: verb.name,
                    description: verb.description,
                    category: verb.category,
                    arguments,
                    attributes: verb.attributes,
                })
                .is_err()
            {
                progress
                    .network_errors
                    .push(format!("outbound channel closed for {connection:?}"));
                break;
            }
            procedures.push(RegisteredVerb {
                procedure: verb.procedure,
                argument_types: verb.argument_types,
                source,
            });
        }
        self.registered_verbs.insert(connection, procedures);
        let mut panel_tabs = Vec::new();
        for (category, _, _) in &stat_panel_verbs {
            if !panel_tabs.contains(category) {
                panel_tabs.push(category.clone());
            }
        }
        let message = serde_json::json!({
            "type": "init_verbs",
            "payload": {
                "panel_tabs": panel_tabs,
                "verblist": stat_panel_verbs,
            }
        })
        .to_string();
        self.send_to(
            vec![connection],
            RuntimeServerCommand::TargetedOutput {
                text: percent_encode_tgui_message(&message).into_bytes(),
                control: b"statbrowser:update".to_vec(),
            },
            progress,
        );
        // CHOMP normally publishes this from SSstatpanels after the browser is
        // ready.  Keep the Status tab usable even while later subsystem
        // initialization is incomplete (or a project subsystem fails).
        let status_message = serde_json::json!({
            "type": "update_stat",
            "payload": {
                "ping_str": "Connected to RustyDream",
                "global_data": ["Space Station 13"],
                "other_str": [],
            }
        })
        .to_string();
        self.send_to(
            vec![connection],
            RuntimeServerCommand::TargetedOutput {
                text: percent_encode_tgui_message(&status_message).into_bytes(),
                control: b"statbrowser:update".to_vec(),
            },
            progress,
        );
    }

    fn publish_client_mob_appearance(
        &self,
        runtime: &impl WorldThreadRuntime,
        connection: ConnectionId,
        bind_reference: bool,
        progress: &mut LiveWorldProgress,
    ) {
        let Some(mob) = self
            .lifecycle
            .session(connection)
            .and_then(|session| session.mob)
        else {
            progress
                .network_errors
                .push(format!("login completed without a mob for {connection:?}"));
            return;
        };
        let entity = bevy_ecs::entity::Entity::from_bits(mob.0);
        let appearance = match runtime.atom_appearance_snapshot(entity) {
            Ok(appearance) => runtime_movable_appearance(appearance),
            Err(error) => {
                progress.network_errors.push(format!(
                    "failed to snapshot client mob appearance for {connection:?}: {error}"
                ));
                return;
            }
        };
        self.send_to(
            vec![connection],
            RuntimeServerCommand::SetClientMobAppearance {
                appearance,
                bind_reference,
                verb_indices: self.registered_verbs.get(&connection).map_or_else(
                    Vec::new,
                    |verbs| {
                        (0..verbs.len())
                            .filter_map(|index| u16::try_from(index).ok())
                            .collect()
                    },
                ),
            },
            progress,
        );
    }

    fn route_output_event(
        &self,
        runtime: &impl WorldThreadRuntime,
        event: DmOutputEvent,
        progress: &mut LiveWorldProgress,
    ) {
        let recipients = match event.target {
            DmOutputTarget::WorldLog => {
                tracing::info!(target: "rustydream::dm", "{}", runtime.display_value(&event.value));
                return;
            }
            DmOutputTarget::Entity(entity) if runtime.is_world_entity(entity) => self
                .transports
                .values()
                .filter(|transport| transport.authenticated)
                .map(|transport| transport.connection)
                .collect(),
            DmOutputTarget::Entity(entity) => self.connections_for_entity(entity),
        };
        let text = runtime.display_value(&event.value).into_bytes();
        self.send_to(
            recipients,
            RuntimeServerCommand::TargetedOutput {
                text,
                control: b"output".to_vec(),
            },
            progress,
        );
    }

    fn route_ui_event(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        event: DmUiEvent,
        progress: &mut LiveWorldProgress,
    ) {
        match event {
            DmUiEvent::Prompt {
                prompt_id,
                recipient,
                type_mask,
                title,
                message,
                default_value,
                choices,
            } => {
                let recipients = self.connections_for_value(&recipient);
                if recipients.len() != 1 {
                    progress.network_errors.push(format!(
                        "prompt {prompt_id} resolved to {} client connections",
                        recipients.len()
                    ));
                    if let Err(error) = runtime.resume_prompt(prompt_id, DmValue::Null) {
                        progress.network_errors.push(error);
                    }
                    return;
                }
                let command = if let Some(choices) = choices {
                    let buttons = choices
                        .values()
                        .into_iter()
                        .map(|value| match value {
                            DmValue::String(value) => Some(value.into_bytes()),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>();
                    match buttons {
                        Some(buttons) if buttons.len() <= 3 => RuntimeServerCommand::Alert {
                            prompt_id,
                            title: title.into_bytes(),
                            message: message.into_bytes(),
                            buttons,
                        },
                        _ => {
                            progress.network_errors.push(format!(
                                "prompt {prompt_id} requires an unsupported external choice list"
                            ));
                            if let Err(error) = runtime.resume_prompt(prompt_id, DmValue::Null) {
                                progress.network_errors.push(error);
                            }
                            return;
                        }
                    }
                } else {
                    RuntimeServerCommand::Prompt {
                        prompt_id,
                        title: title.into_bytes(),
                        default_value: runtime.display_value(&default_value).into_bytes(),
                        message: message.into_bytes(),
                        input_flags: prompt_input_flags(type_mask),
                    }
                };
                self.pending_prompt_owners
                    .insert(prompt_id, (recipients[0], type_mask));
                self.send_to(recipients, command, progress);
            }
            DmUiEvent::Browse {
                recipient,
                body,
                options,
            } => {
                let recipients = self.connections_for_value(&recipient);
                let close = matches!(body, DmValue::Null);
                self.send_to(
                    recipients,
                    RuntimeServerCommand::Browse {
                        html: if close {
                            Vec::new()
                        } else {
                            runtime.display_value(&body).into_bytes()
                        },
                        options: options.into_bytes(),
                        operation: u8::from(close),
                    },
                    progress,
                );
            }
            DmUiEvent::OutputControl {
                recipient,
                message,
                control,
            } => self.send_to(
                self.connections_for_value(&recipient),
                RuntimeServerCommand::TargetedOutput {
                    text: runtime.display_value(&message).into_bytes(),
                    control: control.into_bytes(),
                },
                progress,
            ),
            DmUiEvent::BrowseResource {
                recipient,
                resource,
                filename,
            } => {
                let logical_path = match resource {
                    DmValue::ResourcePath(path) | DmValue::String(path) => path,
                    value => {
                        progress.network_errors.push(format!(
                            "browse_rsc requires a resource path, received {value:?}"
                        ));
                        return;
                    }
                };
                let filename = filename.unwrap_or_else(|| {
                    std::path::Path::new(&logical_path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("resource.dat")
                        .to_owned()
                });
                self.send_to(
                    self.connections_for_value(&recipient),
                    RuntimeServerCommand::BrowseResource {
                        logical_path,
                        filename,
                    },
                    progress,
                );
            }
            DmUiEvent::Winset {
                recipient,
                control,
                parameters,
            } => self.send_to(
                self.connections_for_value(&recipient),
                RuntimeServerCommand::Winset {
                    control: control.into_bytes(),
                    parameters: parameters.into_bytes(),
                },
                progress,
            ),
            DmUiEvent::InterfaceQuery { recipient, control } => self.send_to(
                self.connections_for_value(&recipient),
                RuntimeServerCommand::InterfaceQuery {
                    control: control.into_bytes(),
                },
                progress,
            ),
        }
    }

    fn connections_for_value(&self, value: &DmValue) -> Vec<ConnectionId> {
        match value {
            DmValue::Entity(entity) => self.connections_for_entity(*entity),
            _ => Vec::new(),
        }
    }

    fn connections_for_entity(&self, entity: bevy_ecs::entity::Entity) -> Vec<ConnectionId> {
        let id = rustydream_server::client_lifecycle::RuntimeEntityId(entity.to_bits());
        self.lifecycle
            .connections()
            .filter(|connection| {
                self.lifecycle
                    .session(*connection)
                    .is_some_and(|session| session.client == Some(id) || session.mob == Some(id))
            })
            .collect()
    }

    fn send_to(
        &self,
        recipients: Vec<ConnectionId>,
        command: RuntimeServerCommand,
        progress: &mut LiveWorldProgress,
    ) {
        if recipients.is_empty() {
            tracing::warn!(
                ?command,
                "dropping DM client command because its recipient is not attached to a live connection"
            );
        }
        for connection in recipients {
            let result = self
                .outbound
                .get(&connection)
                .ok_or_else(|| format!("no outbound channel for {connection:?}"))
                .and_then(|sender| {
                    sender
                        .send(command.clone())
                        .map_err(|_| format!("outbound channel closed for {connection:?}"))
                });
            if let Err(error) = result {
                progress.network_errors.push(error);
            }
        }
    }
}

fn resolve_type_proc(program: &Program, mut type_id: u32, name: &str) -> Option<u32> {
    loop {
        let ty = program.types.iter().find(|ty| ty.id == Some(type_id))?;
        if let Some(id) = ty.procedures.get(name).and_then(|ids| ids.last()) {
            return Some(*id);
        }
        type_id = ty.parent_id?;
    }
}

fn percent_encode_tgui_message(message: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(message.len());
    for byte in message.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    encoded
}

/// OpenDream records an initializer only on the type which introduces one.
/// A leaf type with no initializer still runs the nearest inherited `<init>`;
/// that initializer chains through its own parents with `ParentCurrent`.
fn resolve_type_initializer(program: &Program, mut type_id: u32) -> Option<u32> {
    loop {
        let ty = program.types.iter().find(|ty| ty.id == Some(type_id))?;
        if let Some(initializer) = ty.init_procedure {
            return Some(initializer);
        }
        type_id = ty.parent_id?;
    }
}

fn runtime_movable_appearance(appearance: AtomAppearanceSnapshot) -> RuntimeAppearance {
    RuntimeAppearance {
        id: 0,
        kind: RuntimeAppearanceKind::Movable,
        name: appearance.name,
        description: appearance.description,
        icon: appearance.icon,
        icon_state: appearance.icon_state,
        direction: appearance.direction,
        opacity: appearance.opacity,
        density: appearance.density,
        luminosity: appearance.luminosity,
        layer_bits: appearance.layer_bits,
        plane: appearance.plane,
        invisibility: appearance.invisibility,
        pixel_x: appearance.pixel_x,
        pixel_y: appearance.pixel_y,
        pixel_w: appearance.pixel_w,
        pixel_z: appearance.pixel_z,
        alpha: appearance.alpha,
        color: appearance.color,
        blend_mode: appearance.blend_mode,
        appearance_flags: appearance.appearance_flags,
        text: None,
        client: false,
        verbs: Vec::new(),
        screen_loc: None,
    }
}

fn verb_argument_descriptor(value_type: u32) -> Option<FixedVerbArgumentDescriptor> {
    const NULL: u32 = 0x1;
    const TEXT: u32 = 0x2;
    const ATOMS: u32 = 0x4 | 0x8 | 0x10 | 0x80;
    const NUM: u32 = 0x20;
    const MESSAGE: u32 = 0x40;
    const COLOR: u32 = 0x100;
    const FILES: u32 = 0x200 | 0x800 | 0x1000;
    const COMMAND_TEXT: u32 = 0x400;

    let base = value_type & !NULL;
    let mut classes = Vec::new();
    if base & (TEXT | COMMAND_TEXT) != 0 {
        classes.push(0x04);
    }
    if base & ATOMS != 0 {
        let mut flags = 0;
        for (dm, wire) in [(0x4, 0x02), (0x8, 0x01), (0x10, 0x20), (0x80, 0x0100)] {
            if base & dm != 0 {
                flags |= wire;
            }
        }
        classes.push(flags);
    }
    if base & NUM != 0 {
        classes.push(0x08);
    }
    if base & MESSAGE != 0 {
        classes.push(0x0800);
    }
    if base & COLOR != 0 {
        classes.push(0x0002_0000);
    }
    if base & FILES != 0 {
        classes.push(0x10);
    }
    if base == 0 || classes.len() != 1 {
        return None;
    }
    Some(FixedVerbArgumentDescriptor {
        input_flags: classes[0] | if value_type & NULL != 0 { 0x80 } else { 0 },
        descriptor_flags: 0x7d,
        source_metadata: 0x01,
    })
}

fn prompt_input_flags(value_type: u32) -> u32 {
    if value_type == 0 {
        return 0x1000;
    }
    let mut flags = 0;
    for (dm, wire) in [
        (0x1, 0x80),
        (0x2, 0x04),
        (0x4, 0x02),
        (0x8, 0x01),
        (0x10, 0x20),
        (0x20, 0x08),
        (0x40, 0x0800),
        (0x80, 0x0100),
        (0x100, 0x0002_0000),
        (0x200, 0x10),
        (0x400, 0x4000),
        (0x800, 0x0400),
        (0x1000, 0x0200),
    ] {
        if value_type & dm != 0 {
            flags |= wire;
        }
    }
    flags
}

fn parse_href_list(href: &str) -> Result<DmValue, String> {
    let query = href
        .split_once('?')
        .map_or_else(|| href.trim_start_matches('?'), |(_, query)| query);
    let mut entries = Vec::new();
    for field in query.split('&').filter(|field| !field.is_empty()) {
        let (key, value) = field.split_once('=').unwrap_or((field, ""));
        entries.push((
            DmValue::String(percent_decode_topic(key)?),
            DmValue::String(percent_decode_topic(value)?),
        ));
    }
    Ok(DmValue::associative_list(entries))
}

fn percent_decode_topic(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' => {
                let pair = bytes
                    .get(index + 1..index + 3)
                    .ok_or_else(|| "truncated percent escape in Topic href".to_string())?;
                let high = hex_nibble(pair[0])
                    .ok_or_else(|| "invalid percent escape in Topic href".to_string())?;
                let low = hex_nibble(pair[1])
                    .ok_or_else(|| "invalid percent escape in Topic href".to_string())?;
                decoded.push((high << 4) | low);
                index += 3;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).map_err(|_| "decoded Topic field is not valid UTF-8".into())
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn reference_class_mask(value_type: u32) -> ClientReferenceClassMask {
    let mut accepted = ClientReferenceClassMask::empty();
    for (dm, class) in [
        (0x4, ClientReferenceClassMask::MOB),
        (0x8, ClientReferenceClassMask::OBJ),
        (0x10, ClientReferenceClassMask::TURF),
        (0x80, ClientReferenceClassMask::AREA),
    ] {
        if value_type & dm != 0 {
            accepted = accepted.union(class);
        }
    }
    accepted
}

fn convert_verb_argument(
    value: OwnedClientTypedValue,
    value_type: u32,
    references: Option<&ClientReferenceRegistry<bevy_ecs::entity::Entity>>,
) -> Result<DmValue, String> {
    const NULL: u32 = 0x1;
    const TEXT: u32 = 0x2;
    const NUM: u32 = 0x20;
    const MESSAGE: u32 = 0x40;
    const COLOR: u32 = 0x100;
    const FILES: u32 = 0x200 | 0x800 | 0x1000;
    const COMMAND_TEXT: u32 = 0x400;

    match value.semantic() {
        ClientTypedValueSemantic::Null if value_type & NULL != 0 => Ok(DmValue::Null),
        ClientTypedValueSemantic::NumberBits(bits) if value_type & NUM != 0 => {
            let value = f32::from_bits(bits);
            value
                .is_finite()
                .then_some(DmValue::Number(f64::from(value)))
                .ok_or_else(|| "non-finite numeric value".into())
        }
        ClientTypedValueSemantic::Text(bytes) | ClientTypedValueSemantic::AlternateText(bytes)
            if value_type & NUM != 0 =>
        {
            let text = std::str::from_utf8(bytes).map_err(|_| "number is not valid UTF-8")?;
            let value = text
                .parse::<f64>()
                .map_err(|_| format!("invalid numeric argument {text:?}"))?;
            value
                .is_finite()
                .then_some(DmValue::Number(value))
                .ok_or_else(|| "non-finite numeric value".into())
        }
        ClientTypedValueSemantic::Text(bytes) | ClientTypedValueSemantic::AlternateText(bytes)
            if value_type & (TEXT | MESSAGE | COLOR | COMMAND_TEXT) != 0 =>
        {
            String::from_utf8(bytes.to_vec())
                .map(DmValue::String)
                .map_err(|_| "text is not valid UTF-8".into())
        }
        ClientTypedValueSemantic::Text(bytes) | ClientTypedValueSemantic::AlternateText(bytes)
            if value_type & FILES != 0 =>
        {
            String::from_utf8(bytes.to_vec())
                .map(DmValue::ResourcePath)
                .map_err(|_| "file path is not valid UTF-8".into())
        }
        ClientTypedValueSemantic::Reference(reference) => references
            .and_then(|registry| registry.resolve(reference, reference_class_mask(value_type)))
            .copied()
            .map(DmValue::Entity)
            .ok_or_else(|| {
                format!(
                    "unknown, stale, or class-incompatible client reference kind={} index={} for DM type mask {value_type:#x}",
                    reference.kind, reference.index
                )
            }),
        other => Err(format!(
            "wire value {other:?} does not match DM type mask {value_type:#x}"
        )),
    }
}

fn convert_prompt_reply(
    value: OwnedClientTypedValue,
    value_type: u32,
    references: Option<&ClientReferenceRegistry<bevy_ecs::entity::Entity>>,
) -> Result<DmValue, String> {
    if value_type != 0 {
        return convert_verb_argument(value, value_type, references);
    }
    match value.semantic() {
        ClientTypedValueSemantic::Null => Ok(DmValue::Null),
        ClientTypedValueSemantic::NumberBits(bits) => {
            let value = f32::from_bits(bits);
            value
                .is_finite()
                .then_some(DmValue::Number(f64::from(value)))
                .ok_or_else(|| "non-finite prompt number".into())
        }
        ClientTypedValueSemantic::Text(bytes) | ClientTypedValueSemantic::AlternateText(bytes) => {
            String::from_utf8(bytes.to_vec())
                .map(DmValue::String)
                .map_err(|_| "prompt text is not valid UTF-8".into())
        }
        ClientTypedValueSemantic::Reference(reference) => references
            .and_then(|registry| registry.resolve(reference, ClientReferenceClassMask::ALL_ATOMS))
            .copied()
            .map(DmValue::Entity)
            .ok_or_else(|| {
                format!(
                    "unknown or stale prompt client reference kind={} index={}",
                    reference.kind, reference.index
                )
            }),
        other => Err(format!(
            "prompt reply {other:?} requires unresolved client-reference correlation"
        )),
    }
}

#[cfg(test)]
mod verb_argument_tests {
    use super::*;

    #[test]
    fn descriptor_maps_opendream_dm_type_masks() {
        assert_eq!(verb_argument_descriptor(0x2).unwrap().input_flags, 0x04);
        assert_eq!(
            verb_argument_descriptor(0x20 | 0x1).unwrap().input_flags,
            0x88
        );
        assert_eq!(verb_argument_descriptor(0x40).unwrap().input_flags, 0x0800);
        assert_eq!(
            verb_argument_descriptor(0x100).unwrap().input_flags,
            0x0002_0000
        );
        assert_eq!(verb_argument_descriptor(0x200).unwrap().input_flags, 0x10);
        assert!(verb_argument_descriptor(0).is_none());
        assert_eq!(verb_argument_descriptor(0x4).unwrap().input_flags, 0x02);
        assert_eq!(verb_argument_descriptor(0x8).unwrap().input_flags, 0x01);
        assert_eq!(verb_argument_descriptor(0x10).unwrap().input_flags, 0x20);
        assert_eq!(verb_argument_descriptor(0x80).unwrap().input_flags, 0x0100);
        assert!(verb_argument_descriptor(0x2 | 0x20).is_none());
    }

    #[test]
    fn conversion_is_typed_and_rejects_mismatches() {
        assert_eq!(
            convert_verb_argument(OwnedClientTypedValue::Text(b"hello".to_vec()), 0x2, None)
                .unwrap(),
            DmValue::String("hello".into())
        );
        assert_eq!(
            convert_verb_argument(
                OwnedClientTypedValue::NumberBits(12.5_f32.to_bits()),
                0x20,
                None,
            )
            .unwrap(),
            DmValue::Number(12.5)
        );
        assert_eq!(
            convert_verb_argument(
                OwnedClientTypedValue::Text(b"221.00876".to_vec()),
                0x20,
                None,
            )
            .unwrap(),
            DmValue::Number(221.00876)
        );
        assert!(
            convert_verb_argument(
                OwnedClientTypedValue::Text(b"not-a-number".to_vec()),
                0x20,
                None,
            )
            .is_err()
        );
        assert_eq!(
            convert_verb_argument(
                OwnedClientTypedValue::TaggedZero {
                    discriminator: 0,
                    scalar_bits: 0,
                },
                0x21,
                None,
            )
            .unwrap(),
            DmValue::Null
        );
    }

    #[test]
    fn client_atom_conversion_is_connection_local_and_class_checked() {
        let mob = bevy_ecs::entity::Entity::from_bits(41);
        let object = bevy_ecs::entity::Entity::from_bits(42);
        let mut registry = ClientReferenceRegistry::default();
        registry
            .register(
                ClientReferenceKey {
                    kind: ClientCidNamespace::TableA as u8,
                    index: 0,
                },
                ClientReferenceObjectClass::Mob,
                mob,
            )
            .unwrap();
        registry
            .register(
                ClientReferenceKey {
                    kind: ClientCidNamespace::TableA as u8,
                    index: 7,
                },
                ClientReferenceObjectClass::Obj,
                object,
            )
            .unwrap();
        let reference = |index| OwnedClientTypedValue::TaggedThree {
            first: ClientCidNamespace::TableA as u16,
            second: index,
            trailing: b"ignored label".to_vec(),
        };

        assert_eq!(
            convert_verb_argument(reference(0), 0x4, Some(&registry)).unwrap(),
            DmValue::Entity(mob)
        );
        assert!(convert_verb_argument(reference(0), 0x8, Some(&registry)).is_err());
        assert!(convert_verb_argument(reference(7), 0x8, None).is_err());
        assert!(convert_verb_argument(reference(99), 0x4, Some(&registry)).is_err());
        assert_eq!(
            convert_prompt_reply(reference(7), 0, Some(&registry)).unwrap(),
            DmValue::Entity(object)
        );
    }

    #[test]
    fn topic_href_list_decodes_query_fields() {
        let parsed = parse_href_list("?src=abc%201&action=open+panel&empty").unwrap();
        let DmValue::AssociativeList(parsed) = parsed else {
            panic!("href_list was not associative");
        };
        assert_eq!(
            parsed.get(&DmValue::String("src".into())),
            DmValue::String("abc 1".into())
        );
        assert_eq!(
            parsed.get(&DmValue::String("action".into())),
            DmValue::String("open panel".into())
        );
        assert_eq!(
            parsed.get(&DmValue::String("empty".into())),
            DmValue::String(String::new())
        );
        assert!(parse_href_list("?bad=%x0").is_err());
    }
}
