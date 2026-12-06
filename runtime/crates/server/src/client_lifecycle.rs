//! Pure state-machine boundary between network connections and the DM world.
//!
//! Effects are intentionally returned rather than executed. The owning world
//! thread translates them into ECS allocation and scheduler/procedure calls.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectionId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeEntityId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldReadiness {
    Starting,
    Ready,
    ShuttingDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginState {
    WaitingForWorld,
    CreatingClient,
    Ready,
    LoggingIn,
    LoggedIn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientSession {
    pub connection: ConnectionId,
    pub ckey: String,
    pub state: LoginState,
    pub client: Option<RuntimeEntityId>,
    pub mob: Option<RuntimeEntityId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientLifecycleEffect {
    CreateClient {
        connection: ConnectionId,
        ckey: String,
    },
    InvokeLogin {
        connection: ConnectionId,
        client: RuntimeEntityId,
    },
    InvokeLogout {
        connection: ConnectionId,
        client: RuntimeEntityId,
        mob: Option<RuntimeEntityId>,
    },
    DeleteClient {
        client: RuntimeEntityId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClientLifecycleError {
    #[error("connection {0:?} is already registered")]
    DuplicateConnection(ConnectionId),
    #[error("unknown connection {0:?}")]
    UnknownConnection(ConnectionId),
    #[error("world is shutting down")]
    WorldShuttingDown,
    #[error("connection {connection:?} is in {actual:?}, expected {expected:?}")]
    InvalidState {
        connection: ConnectionId,
        expected: LoginState,
        actual: LoginState,
    },
    #[error("runtime entity {0:?} is already assigned to another client")]
    MobAlreadyAssigned(RuntimeEntityId),
    #[error(
        "connection {connection:?} already has client {existing:?}, cannot assign {requested:?}"
    )]
    ClientAlreadyAssigned {
        connection: ConnectionId,
        existing: RuntimeEntityId,
        requested: RuntimeEntityId,
    },
}

pub struct ClientLifecycle {
    readiness: WorldReadiness,
    sessions: BTreeMap<ConnectionId, ClientSession>,
    mob_owners: BTreeMap<RuntimeEntityId, ConnectionId>,
}

impl Default for ClientLifecycle {
    fn default() -> Self {
        Self {
            readiness: WorldReadiness::Starting,
            sessions: BTreeMap::new(),
            mob_owners: BTreeMap::new(),
        }
    }
}

impl ClientLifecycle {
    pub fn readiness(&self) -> WorldReadiness {
        self.readiness
    }

    pub fn session(&self, connection: ConnectionId) -> Option<&ClientSession> {
        self.sessions.get(&connection)
    }

    pub fn connections(&self) -> impl ExactSizeIterator<Item = ConnectionId> + '_ {
        self.sessions.keys().copied()
    }

    pub fn connect(
        &mut self,
        connection: ConnectionId,
        ckey: impl Into<String>,
    ) -> Result<Vec<ClientLifecycleEffect>, ClientLifecycleError> {
        if self.readiness == WorldReadiness::ShuttingDown {
            return Err(ClientLifecycleError::WorldShuttingDown);
        }
        if self.sessions.contains_key(&connection) {
            return Err(ClientLifecycleError::DuplicateConnection(connection));
        }
        let ckey = ckey.into();
        let ready = self.readiness == WorldReadiness::Ready;
        self.sessions.insert(
            connection,
            ClientSession {
                connection,
                ckey: ckey.clone(),
                state: if ready {
                    LoginState::CreatingClient
                } else {
                    LoginState::WaitingForWorld
                },
                client: None,
                mob: None,
            },
        );
        Ok(if ready {
            vec![ClientLifecycleEffect::CreateClient { connection, ckey }]
        } else {
            Vec::new()
        })
    }

    /// Publish world startup only after globals, maps, and `world.New()` have
    /// completed. Pending network connections then become world-thread work.
    pub fn world_ready(&mut self) -> Result<Vec<ClientLifecycleEffect>, ClientLifecycleError> {
        if self.readiness == WorldReadiness::ShuttingDown {
            return Err(ClientLifecycleError::WorldShuttingDown);
        }
        self.readiness = WorldReadiness::Ready;
        let mut effects = Vec::new();
        for session in self.sessions.values_mut() {
            if session.state == LoginState::WaitingForWorld {
                session.state = LoginState::CreatingClient;
                effects.push(ClientLifecycleEffect::CreateClient {
                    connection: session.connection,
                    ckey: session.ckey.clone(),
                });
            }
        }
        Ok(effects)
    }

    pub fn client_created(
        &mut self,
        connection: ConnectionId,
        client: RuntimeEntityId,
    ) -> Result<(), ClientLifecycleError> {
        let session = self.session_mut_in(connection, LoginState::CreatingClient)?;
        if let Some(existing) = session.client.filter(|allocated| *allocated != client) {
            return Err(ClientLifecycleError::ClientAlreadyAssigned {
                connection,
                existing,
                requested: client,
            });
        }
        session.client = Some(client);
        session.state = LoginState::Ready;
        Ok(())
    }

    /// Publish the allocated `/client` identity before its constructor runs.
    /// BYOND permits output and detached work from `/client/New`; login remains
    /// gated until [`Self::client_created`] commits constructor completion.
    pub fn client_allocated(
        &mut self,
        connection: ConnectionId,
        client: RuntimeEntityId,
    ) -> Result<(), ClientLifecycleError> {
        let session = self.session_mut_in(connection, LoginState::CreatingClient)?;
        if let Some(existing) = session.client.filter(|allocated| *allocated != client) {
            return Err(ClientLifecycleError::ClientAlreadyAssigned {
                connection,
                existing,
                requested: client,
            });
        }
        session.client = Some(client);
        Ok(())
    }

    /// Roll back a failed world-thread client allocation or constructor. The
    /// connection may retry `connect`; no half-created runtime entity remains
    /// associated with the lifecycle state machine.
    pub fn client_creation_failed(
        &mut self,
        connection: ConnectionId,
    ) -> Result<ClientSession, ClientLifecycleError> {
        self.session_mut_in(connection, LoginState::CreatingClient)?;
        Ok(self
            .sessions
            .remove(&connection)
            .expect("validated session still exists"))
    }

    pub fn begin_login(
        &mut self,
        connection: ConnectionId,
    ) -> Result<ClientLifecycleEffect, ClientLifecycleError> {
        let session = self.session_mut_in(connection, LoginState::Ready)?;
        let client = session.client.expect("Ready sessions have a client");
        session.state = LoginState::LoggingIn;
        Ok(ClientLifecycleEffect::InvokeLogin { connection, client })
    }

    pub fn finish_login(
        &mut self,
        connection: ConnectionId,
        accepted: bool,
    ) -> Result<(), ClientLifecycleError> {
        let session = self.session_mut_in(connection, LoginState::LoggingIn)?;
        session.state = if accepted {
            LoginState::LoggedIn
        } else {
            LoginState::Ready
        };
        Ok(())
    }

    /// Associate `client.mob` after validating exclusivity, then commit both
    /// indexes together. Passing `None` cleanly detaches the current mob.
    pub fn associate_mob(
        &mut self,
        connection: ConnectionId,
        mob: Option<RuntimeEntityId>,
    ) -> Result<(), ClientLifecycleError> {
        let session = self
            .sessions
            .get(&connection)
            .ok_or(ClientLifecycleError::UnknownConnection(connection))?;
        if let Some(mob) = mob {
            if self
                .mob_owners
                .get(&mob)
                .is_some_and(|owner| *owner != connection)
            {
                return Err(ClientLifecycleError::MobAlreadyAssigned(mob));
            }
        }
        let old = session.mob;
        if let Some(old) = old {
            self.mob_owners.remove(&old);
        }
        self.sessions.get_mut(&connection).unwrap().mob = mob;
        if let Some(mob) = mob {
            self.mob_owners.insert(mob, connection);
        }
        Ok(())
    }

    pub fn disconnect(
        &mut self,
        connection: ConnectionId,
    ) -> Result<Vec<ClientLifecycleEffect>, ClientLifecycleError> {
        let session = self
            .sessions
            .remove(&connection)
            .ok_or(ClientLifecycleError::UnknownConnection(connection))?;
        if let Some(mob) = session.mob {
            self.mob_owners.remove(&mob);
        }
        let Some(client) = session.client else {
            return Ok(Vec::new());
        };
        Ok(if session.state == LoginState::CreatingClient {
            vec![ClientLifecycleEffect::DeleteClient { client }]
        } else {
            vec![
                ClientLifecycleEffect::InvokeLogout {
                    connection,
                    client,
                    mob: session.mob,
                },
                ClientLifecycleEffect::DeleteClient { client },
            ]
        })
    }

    pub fn begin_shutdown(&mut self) {
        self.readiness = WorldReadiness::ShuttingDown;
    }

    /// Stop accepting clients and detach every current session in stable
    /// connection order. The returned effects retain the ordinary
    /// Logout-before-delete contract and must be completed by the world thread.
    pub fn shutdown(&mut self) -> Vec<ClientLifecycleEffect> {
        self.readiness = WorldReadiness::ShuttingDown;
        let connections: Vec<_> = self.sessions.keys().copied().collect();
        let mut effects = Vec::new();
        for connection in connections {
            // The key came from this map and no callback runs while it is
            // drained, so UnknownConnection is impossible.
            effects.extend(
                self.disconnect(connection)
                    .expect("shutdown connection remains registered"),
            );
        }
        effects
    }

    fn session_mut_in(
        &mut self,
        connection: ConnectionId,
        expected: LoginState,
    ) -> Result<&mut ClientSession, ClientLifecycleError> {
        let session = self
            .sessions
            .get_mut(&connection)
            .ok_or(ClientLifecycleError::UnknownConnection(connection))?;
        if session.state != expected {
            return Err(ClientLifecycleError::InvalidState {
                connection,
                expected,
                actual: session.state,
            });
        }
        Ok(session)
    }
}
