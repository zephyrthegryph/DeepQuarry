//! Deterministic world state independent of any client wire protocol.

mod appearance;
mod effects;
mod lifetime;

pub use appearance::{
    Appearance, AppearanceAssignment, AppearanceDependencies, AppearanceDirty, AppearanceId,
    AppearanceStore, ResourceDependency, ResourceKind, VisualRef,
};
pub use effects::{
    ClientEffect, ClientEffectDelta, PromptId, PromptKind, PromptRequest, PromptResponse,
    SessionEffects, SoundChannelState, SoundPlayback, SoundUpdate, DEFAULT_MAX_PENDING_EFFECTS,
};
pub use lifetime::{
    BeginDel, DelToken, DmReference, DmReferenceValue, LifetimeError, Reclaimed, ReferenceState,
    ReferenceTable, WeakDmReference,
};

use rustydream_ir::Constant;
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AtomId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Position {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub id: AtomId,
    pub type_path: String,
    pub position: Option<Position>,
    pub vars: BTreeMap<String, Constant>,
    pub appearance: AppearanceId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: SessionId,
    pub ckey: String,
    pub mob: Option<AtomId>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WorldDelta {
    Started,
    TickAdvanced(u64),
    Shutdown,
    AtomCreated(Atom),
    AtomMoved {
        atom: AtomId,
        from: Option<Position>,
        to: Option<Position>,
    },
    AtomVarChanged {
        atom: AtomId,
        name: String,
        value: Constant,
    },
    AtomDeletionStarted {
        atom: AtomId,
        reference: DmReference,
    },
    AtomLogicallyDeleted {
        atom: AtomId,
        reference: DmReference,
    },
    AtomRemoved(AtomId),
    SessionJoined(Session),
    SessionMobChanged {
        session: SessionId,
        from: Option<AtomId>,
        to: Option<AtomId>,
    },
    Output {
        session: Option<SessionId>,
        channel: String,
        text: String,
    },
    AppearanceChanged(AppearanceAssignment),
    ClientEffect(ClientEffectDelta),
    SessionLeft(SessionId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldError {
    UnknownAtom(AtomId),
    UnknownSession(SessionId),
    NotRunning,
    AlreadyRunning,
    EffectQueueFull {
        limit: usize,
    },
    UnknownPrompt {
        session: SessionId,
        prompt: PromptId,
    },
    PromptResponseMismatch {
        session: SessionId,
        prompt: PromptId,
    },
    NoSoundOnChannel {
        session: SessionId,
        channel: u16,
    },
    Lifetime(LifetimeError),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lifecycle {
    #[default]
    Created,
    Running,
    Stopped,
}

pub struct World {
    next_atom: u64,
    next_session: u64,
    atoms: BTreeMap<AtomId, Atom>,
    atom_references: BTreeMap<AtomId, DmReference>,
    references: ReferenceTable<AtomId>,
    sessions: BTreeMap<SessionId, Session>,
    appearances: AppearanceStore,
    session_appearances: BTreeMap<(SessionId, AtomId), AppearanceId>,
    session_effects: BTreeMap<SessionId, SessionEffects>,
    deltas: VecDeque<WorldDelta>,
    next_effect_sequence: u64,
    next_prompt: u64,
    max_pending_effects: usize,
    lifecycle: Lifecycle,
    tick: u64,
}

impl Default for World {
    fn default() -> Self {
        Self {
            next_atom: 0,
            next_session: 0,
            atoms: BTreeMap::new(),
            atom_references: BTreeMap::new(),
            references: ReferenceTable::default(),
            sessions: BTreeMap::new(),
            appearances: AppearanceStore::default(),
            session_appearances: BTreeMap::new(),
            session_effects: BTreeMap::new(),
            deltas: VecDeque::new(),
            next_effect_sequence: 0,
            next_prompt: 0,
            max_pending_effects: DEFAULT_MAX_PENDING_EFFECTS,
            lifecycle: Lifecycle::default(),
            tick: 0,
        }
    }
}

impl World {
    pub fn lifecycle(&self) -> Lifecycle {
        self.lifecycle
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn start(&mut self) -> Result<(), WorldError> {
        if self.lifecycle == Lifecycle::Running {
            return Err(WorldError::AlreadyRunning);
        }
        self.lifecycle = Lifecycle::Running;
        self.deltas.push_back(WorldDelta::Started);
        Ok(())
    }
    pub fn advance_tick(&mut self) -> Result<u64, WorldError> {
        if self.lifecycle != Lifecycle::Running {
            return Err(WorldError::NotRunning);
        }
        self.tick += 1;
        self.deltas.push_back(WorldDelta::TickAdvanced(self.tick));
        Ok(self.tick)
    }
    pub fn shutdown(&mut self) -> Result<(), WorldError> {
        if self.lifecycle != Lifecycle::Running {
            return Err(WorldError::NotRunning);
        }
        self.lifecycle = Lifecycle::Stopped;
        self.deltas.push_back(WorldDelta::Shutdown);
        Ok(())
    }
    pub fn spawn_atom(
        &mut self,
        type_path: impl Into<String>,
        position: Option<Position>,
    ) -> AtomId {
        let id = AtomId(self.next_atom);
        self.next_atom += 1;
        let appearance = self.appearances.intern(Appearance::default());
        let atom = Atom {
            id,
            type_path: type_path.into(),
            position,
            vars: BTreeMap::new(),
            appearance,
        };
        self.atoms.insert(id, atom.clone());
        let reference = self
            .references
            .allocate(id)
            .expect("AtomId and DM reference slot capacities advance together");
        self.atom_references.insert(id, reference);
        self.deltas.push_back(WorldDelta::AtomCreated(atom));
        id
    }

    pub fn move_atom(&mut self, id: AtomId, to: Option<Position>) -> Result<(), WorldError> {
        if self.atom_reference(id).is_none() {
            return Err(WorldError::UnknownAtom(id));
        }
        let atom = self.atoms.get_mut(&id).ok_or(WorldError::UnknownAtom(id))?;
        let from = atom.position;
        atom.position = to;
        self.deltas
            .push_back(WorldDelta::AtomMoved { atom: id, from, to });
        Ok(())
    }

    pub fn set_var(
        &mut self,
        id: AtomId,
        name: impl Into<String>,
        value: Constant,
    ) -> Result<(), WorldError> {
        if self.atom_reference(id).is_none() {
            return Err(WorldError::UnknownAtom(id));
        }
        let name = name.into();
        self.atoms
            .get_mut(&id)
            .ok_or(WorldError::UnknownAtom(id))?
            .vars
            .insert(name.clone(), value.clone());
        self.deltas.push_back(WorldDelta::AtomVarChanged {
            atom: id,
            name,
            value,
        });
        Ok(())
    }

    pub fn atom_reference(&self, id: AtomId) -> Option<DmReference> {
        let reference = self.atom_references.get(&id).copied()?;
        self.references.resolve(reference).map(|_| reference)
    }

    pub fn atom_for_reference(&self, reference: DmReference) -> Option<AtomId> {
        self.references.resolve(reference).copied()
    }

    pub fn reference_state(&self, reference: DmReference) -> ReferenceState {
        self.references.state(reference)
    }

    pub fn downgrade_reference(&self, reference: DmReference) -> WeakDmReference {
        WeakDmReference::new(reference)
    }

    pub fn upgrade_reference(&self, weak: WeakDmReference) -> Option<DmReference> {
        self.references.upgrade(weak)
    }

    pub fn reference_truthy(&self, value: DmReferenceValue) -> bool {
        self.references.is_truthy(value)
    }

    pub fn references_equal(&self, left: DmReferenceValue, right: DmReferenceValue) -> bool {
        self.references.dm_equal(left, right)
    }

    /// Enter an atom's Del callback. A repeated call while Del is running is
    /// reported as reentrant and does not schedule a second deletion.
    pub fn begin_atom_del(&mut self, id: AtomId) -> Result<BeginDel, WorldError> {
        let reference = self
            .atom_references
            .get(&id)
            .copied()
            .ok_or(WorldError::UnknownAtom(id))?;
        let outcome = self
            .references
            .begin_del(reference)
            .map_err(WorldError::Lifetime)?;
        if matches!(outcome, BeginDel::Started(_)) {
            self.deltas.push_back(WorldDelta::AtomDeletionStarted {
                atom: id,
                reference,
            });
        }
        Ok(outcome)
    }

    /// Complete Del, making the reference immediately null-like while physical
    /// atom/session cleanup remains deferred.
    pub fn finish_atom_del(&mut self, token: DelToken) -> Result<(), WorldError> {
        let atom =
            self.references
                .resolve(token.reference())
                .copied()
                .ok_or(WorldError::Lifetime(LifetimeError::UnknownReference(
                    token.reference(),
                )))?;
        self.references
            .finish_del(token)
            .map_err(WorldError::Lifetime)?;
        self.deltas.push_back(WorldDelta::AtomLogicallyDeleted {
            atom,
            reference: token.reference(),
        });
        Ok(())
    }

    /// Reclaim at most `limit` logically deleted atoms in FIFO order.
    pub fn collect_deferred_deletions(&mut self, limit: usize) -> Vec<Atom> {
        let mut removed = Vec::new();
        for _ in 0..limit {
            let Some(reclaimed) = self.references.reclaim_next() else {
                break;
            };
            if let Some(atom) = self.cleanup_atom(reclaimed.value) {
                removed.push(atom);
            }
        }
        removed
    }

    pub fn pending_deletions(&self) -> usize {
        self.references.pending_cleanup()
    }

    pub fn remove_atom(&mut self, id: AtomId) -> Result<Atom, WorldError> {
        let atom = self
            .atoms
            .get(&id)
            .cloned()
            .ok_or(WorldError::UnknownAtom(id))?;
        let token = match self.begin_atom_del(id)? {
            BeginDel::Started(token) => token,
            BeginDel::Reentrant | BeginDel::AlreadyDeleted => {
                return Err(WorldError::UnknownAtom(id))
            }
        };
        self.finish_atom_del(token)?;
        self.collect_deferred_deletions(1);
        Ok(atom)
    }

    fn cleanup_atom(&mut self, id: AtomId) -> Option<Atom> {
        let atom = self.atoms.remove(&id)?;
        for session in self.sessions.values_mut() {
            if session.mob == Some(id) {
                session.mob = None;
            }
        }
        self.session_appearances.retain(|(_, atom), _| *atom != id);
        for effects in self.session_effects.values_mut() {
            effects.remove_atom(id);
        }
        self.atom_references.remove(&id);
        self.deltas.push_back(WorldDelta::AtomRemoved(id));
        Some(atom)
    }

    pub fn join(&mut self, ckey: impl Into<String>) -> SessionId {
        let id = SessionId(self.next_session);
        self.next_session += 1;
        let session = Session {
            id,
            ckey: normalize_ckey(&ckey.into()),
            mob: None,
        };
        self.sessions.insert(id, session.clone());
        self.session_effects.insert(id, SessionEffects::default());
        self.deltas.push_back(WorldDelta::SessionJoined(session));
        id
    }

    pub fn leave(&mut self, id: SessionId) -> Result<Session, WorldError> {
        let session = self
            .sessions
            .remove(&id)
            .ok_or(WorldError::UnknownSession(id))?;
        self.session_appearances
            .retain(|(session, _), _| *session != id);
        self.session_effects.remove(&id);
        self.deltas.push_back(WorldDelta::SessionLeft(id));
        Ok(session)
    }

    /// Associates a connected session with its controlled mob. Both identifiers
    /// are validated before any state is changed.
    pub fn set_session_mob(
        &mut self,
        session: SessionId,
        mob: Option<AtomId>,
    ) -> Result<(), WorldError> {
        if let Some(atom) = mob {
            if self.atom_reference(atom).is_none() {
                return Err(WorldError::UnknownAtom(atom));
            }
        }
        let current = self
            .sessions
            .get_mut(&session)
            .ok_or(WorldError::UnknownSession(session))?;
        let from = current.mob;
        current.mob = mob;
        self.deltas.push_back(WorldDelta::SessionMobChanged {
            session,
            from,
            to: mob,
        });
        Ok(())
    }

    /// Emits protocol-neutral text, either to one session or as a broadcast.
    pub fn output(
        &mut self,
        session: Option<SessionId>,
        channel: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<(), WorldError> {
        if let Some(id) = session {
            if !self.sessions.contains_key(&id) {
                return Err(WorldError::UnknownSession(id));
            }
        }
        self.deltas.push_back(WorldDelta::Output {
            session,
            channel: channel.into(),
            text: text.into(),
        });
        Ok(())
    }

    /// Changes the number of undrained client effects accepted by this world.
    /// This bound prevents an absent or slow transport from growing memory
    /// without limit. Existing effects are never discarded or reordered.
    pub fn set_max_pending_effects(&mut self, limit: usize) -> Result<(), WorldError> {
        let pending = self.pending_effect_count();
        if pending > limit {
            return Err(WorldError::EffectQueueFull { limit });
        }
        self.max_pending_effects = limit;
        Ok(())
    }

    pub fn session_effects(&self, session: SessionId) -> Option<&SessionEffects> {
        self.session_effects.get(&session)
    }

    pub fn play_sound(
        &mut self,
        session: SessionId,
        sound: SoundPlayback,
    ) -> Result<(), WorldError> {
        self.reserve_effect(session)?;
        let channel = self
            .session_effects
            .get_mut(&session)
            .unwrap()
            .sound_channels
            .entry(sound.channel)
            .or_default();
        if sound.wait && channel.current.is_some() {
            channel.waiting.push_back(sound.clone());
        } else {
            channel.current = Some(sound.clone());
            channel.waiting.clear();
        }
        self.push_effect(session, ClientEffect::SoundPlay(sound));
        Ok(())
    }

    pub fn update_sound(
        &mut self,
        session: SessionId,
        channel: u16,
        update: SoundUpdate,
    ) -> Result<(), WorldError> {
        self.reserve_effect(session)?;
        let playback = self
            .session_effects
            .get_mut(&session)
            .unwrap()
            .sound_channels
            .get_mut(&channel)
            .and_then(|state| state.current.as_mut())
            .ok_or(WorldError::NoSoundOnChannel { session, channel })?;
        if let Some(resource) = &update.resource {
            playback.resource.clone_from(resource);
        }
        if let Some(repeat) = update.repeat {
            playback.repeat = repeat;
        }
        if let Some(wait) = update.wait {
            playback.wait = wait;
        }
        if let Some(volume) = update.volume {
            playback.volume = volume;
        }
        self.push_effect(session, ClientEffect::SoundUpdate { channel, update });
        Ok(())
    }

    pub fn stop_sound(&mut self, session: SessionId, channel: u16) -> Result<(), WorldError> {
        self.reserve_effect(session)?;
        self.session_effects
            .get_mut(&session)
            .unwrap()
            .sound_channels
            .remove(&channel);
        self.push_effect(session, ClientEffect::SoundStop { channel });
        Ok(())
    }

    pub fn browse(
        &mut self,
        session: SessionId,
        window: impl Into<String>,
        content: Option<String>,
    ) -> Result<(), WorldError> {
        self.reserve_effect(session)?;
        let window = window.into();
        let windows = &mut self
            .session_effects
            .get_mut(&session)
            .unwrap()
            .browse_windows;
        match &content {
            Some(content) => {
                windows.insert(window.clone(), content.clone());
            }
            None => {
                windows.remove(&window);
            }
        }
        self.push_effect(session, ClientEffect::Browse { window, content });
        Ok(())
    }

    pub fn browse_resource(
        &mut self,
        session: SessionId,
        resource: impl Into<String>,
        filename: impl Into<String>,
    ) -> Result<(), WorldError> {
        self.reserve_effect(session)?;
        self.push_effect(
            session,
            ClientEffect::BrowseResource {
                resource: resource.into(),
                filename: filename.into(),
            },
        );
        Ok(())
    }

    pub fn browse_rsc(
        &mut self,
        session: SessionId,
        resource: impl Into<String>,
        filename: impl Into<String>,
    ) -> Result<(), WorldError> {
        self.browse_resource(session, resource, filename)
    }

    pub fn winset(
        &mut self,
        session: SessionId,
        control: impl Into<String>,
        params: impl Into<String>,
    ) -> Result<(), WorldError> {
        self.reserve_effect(session)?;
        let control = control.into();
        let params = params.into();
        self.session_effects
            .get_mut(&session)
            .unwrap()
            .winset
            .insert(control.clone(), params.clone());
        self.push_effect(session, ClientEffect::WinSet { control, params });
        Ok(())
    }

    pub fn prompt(
        &mut self,
        session: SessionId,
        title: impl Into<String>,
        message: impl Into<String>,
        kind: PromptKind,
    ) -> Result<PromptId, WorldError> {
        self.reserve_effect(session)?;
        let id = PromptId(self.next_prompt);
        self.next_prompt += 1;
        let request = PromptRequest {
            id,
            title: title.into(),
            message: message.into(),
            kind,
        };
        self.session_effects
            .get_mut(&session)
            .unwrap()
            .pending_prompts
            .insert(id, request.clone());
        self.push_effect(session, ClientEffect::Prompt(request));
        Ok(id)
    }

    pub fn input_prompt(
        &mut self,
        session: SessionId,
        title: impl Into<String>,
        message: impl Into<String>,
        default: Option<String>,
    ) -> Result<PromptId, WorldError> {
        self.prompt(session, title, message, PromptKind::Input { default })
    }

    pub fn alert(
        &mut self,
        session: SessionId,
        title: impl Into<String>,
        message: impl Into<String>,
        buttons: Vec<String>,
    ) -> Result<PromptId, WorldError> {
        self.prompt(session, title, message, PromptKind::Alert { buttons })
    }

    pub fn resolve_prompt(
        &mut self,
        session: SessionId,
        id: PromptId,
        response: PromptResponse,
    ) -> Result<PromptRequest, WorldError> {
        self.reserve_effect(session)?;
        let request = self
            .session_effects
            .get(&session)
            .unwrap()
            .pending_prompts
            .get(&id)
            .ok_or(WorldError::UnknownPrompt {
                session,
                prompt: id,
            })?;
        let matches = matches!(
            (&request.kind, &response),
            (PromptKind::Input { .. }, PromptResponse::Text(_))
                | (PromptKind::Alert { .. }, PromptResponse::Alert(_))
        );
        if !matches {
            return Err(WorldError::PromptResponseMismatch {
                session,
                prompt: id,
            });
        }
        let request = self
            .session_effects
            .get_mut(&session)
            .unwrap()
            .pending_prompts
            .remove(&id)
            .unwrap();
        self.push_effect(session, ClientEffect::PromptResolved { id, response });
        Ok(request)
    }

    pub fn add_screen(&mut self, session: SessionId, atom: AtomId) -> Result<(), WorldError> {
        self.set_visual_membership(session, atom, true, true)
    }

    pub fn remove_screen(&mut self, session: SessionId, atom: AtomId) -> Result<(), WorldError> {
        self.set_visual_membership(session, atom, true, false)
    }

    pub fn add_image(&mut self, session: SessionId, atom: AtomId) -> Result<(), WorldError> {
        self.set_visual_membership(session, atom, false, true)
    }

    pub fn remove_image(&mut self, session: SessionId, atom: AtomId) -> Result<(), WorldError> {
        self.set_visual_membership(session, atom, false, false)
    }

    fn set_visual_membership(
        &mut self,
        session: SessionId,
        atom: AtomId,
        screen: bool,
        present: bool,
    ) -> Result<(), WorldError> {
        if self.atom_reference(atom).is_none() {
            return Err(WorldError::UnknownAtom(atom));
        }
        if !self.sessions.contains_key(&session) {
            return Err(WorldError::UnknownSession(session));
        }
        let effects = self.session_effects.get(&session).unwrap();
        let already = if screen {
            effects.screen.contains(&atom)
        } else {
            effects.images.contains(&atom)
        };
        if already == present {
            return Ok(());
        }
        self.reserve_effect(session)?;
        let effects = self.session_effects.get_mut(&session).unwrap();
        if screen {
            if present {
                effects.screen.insert(atom);
            } else {
                effects.screen.remove(&atom);
            }
        } else if present {
            effects.images.insert(atom);
        } else {
            effects.images.remove(&atom);
        }
        let effect = match (screen, present) {
            (true, true) => ClientEffect::ScreenAdded(atom),
            (true, false) => ClientEffect::ScreenRemoved(atom),
            (false, true) => ClientEffect::ImageAdded(atom),
            (false, false) => ClientEffect::ImageRemoved(atom),
        };
        self.push_effect(session, effect);
        Ok(())
    }

    fn pending_effect_count(&self) -> usize {
        self.deltas
            .iter()
            .filter(|delta| matches!(delta, WorldDelta::ClientEffect(_)))
            .count()
    }

    fn reserve_effect(&self, session: SessionId) -> Result<(), WorldError> {
        if !self.sessions.contains_key(&session) {
            return Err(WorldError::UnknownSession(session));
        }
        if self.pending_effect_count() >= self.max_pending_effects {
            return Err(WorldError::EffectQueueFull {
                limit: self.max_pending_effects,
            });
        }
        Ok(())
    }

    fn push_effect(&mut self, session: SessionId, effect: ClientEffect) {
        let sequence = self.next_effect_sequence;
        self.next_effect_sequence += 1;
        self.deltas
            .push_back(WorldDelta::ClientEffect(ClientEffectDelta {
                sequence,
                session,
                effect,
            }));
    }

    pub fn atoms(&self) -> impl Iterator<Item = &Atom> {
        self.atoms.values().filter(|atom| {
            self.atom_references
                .get(&atom.id)
                .is_some_and(|reference| self.references.resolve(*reference).is_some())
        })
    }

    pub fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.sessions.values()
    }

    pub fn atom(&self, id: AtomId) -> Option<&Atom> {
        self.atom_reference(id).and_then(|_| self.atoms.get(&id))
    }
    pub fn appearances(&self) -> &AppearanceStore {
        &self.appearances
    }

    pub fn effective_appearance(
        &self,
        atom: AtomId,
        session: Option<SessionId>,
    ) -> Option<AppearanceId> {
        self.atom_reference(atom)?;
        let atom_value = self.atoms.get(&atom)?;
        Some(
            session
                .and_then(|session| self.session_appearances.get(&(session, atom)).copied())
                .unwrap_or(atom_value.appearance),
        )
    }

    /// Assigns an immutable appearance snapshot. `session = None` changes the
    /// shared world appearance; a session target changes only that client's
    /// effective appearance and emits a targeted semantic delta.
    pub fn set_appearance(
        &mut self,
        atom: AtomId,
        session: Option<SessionId>,
        appearance: Appearance,
    ) -> Result<AppearanceId, WorldError> {
        if self.atom_reference(atom).is_none() {
            return Err(WorldError::UnknownAtom(atom));
        }
        if let Some(session) = session {
            if !self.sessions.contains_key(&session) {
                return Err(WorldError::UnknownSession(session));
            }
        }
        let from = self.effective_appearance(atom, session).unwrap();
        let old = self.appearances.get(from).unwrap().clone();
        let dirty = AppearanceDirty::between(&old, &appearance);
        let to = self.appearances.intern(appearance);
        if from == to {
            return Ok(to);
        }
        match session {
            Some(session) => {
                self.session_appearances.insert((session, atom), to);
            }
            None => {
                self.atoms.get_mut(&atom).unwrap().appearance = to;
            }
        }
        let dependencies = self.appearances.dependencies(to).unwrap_or_default();
        self.deltas
            .push_back(WorldDelta::AppearanceChanged(AppearanceAssignment {
                atom,
                session,
                from,
                to,
                dirty,
                dependencies,
            }));
        Ok(to)
    }

    /// Copy-on-write mutation of an atom's shared or client-specific snapshot.
    pub fn update_appearance(
        &mut self,
        atom: AtomId,
        session: Option<SessionId>,
        update: impl FnOnce(&mut Appearance),
    ) -> Result<AppearanceId, WorldError> {
        let current = self
            .effective_appearance(atom, session)
            .ok_or(WorldError::UnknownAtom(atom))?;
        let mut appearance = self.appearances.get(current).unwrap().clone();
        update(&mut appearance);
        self.set_appearance(atom, session, appearance)
    }

    /// Removes a client-only override, revealing the atom's current shared
    /// appearance. This does not mutate either immutable snapshot.
    pub fn clear_session_appearance(
        &mut self,
        session: SessionId,
        atom: AtomId,
    ) -> Result<(), WorldError> {
        if !self.sessions.contains_key(&session) {
            return Err(WorldError::UnknownSession(session));
        }
        let shared = self
            .atoms
            .get(&atom)
            .ok_or(WorldError::UnknownAtom(atom))?
            .appearance;
        let Some(from) = self.session_appearances.remove(&(session, atom)) else {
            return Ok(());
        };
        if from != shared {
            let dirty = AppearanceDirty::between(
                self.appearances.get(from).unwrap(),
                self.appearances.get(shared).unwrap(),
            );
            let dependencies = self.appearances.dependencies(shared).unwrap_or_default();
            self.deltas
                .push_back(WorldDelta::AppearanceChanged(AppearanceAssignment {
                    atom,
                    session: Some(session),
                    from,
                    to: shared,
                    dirty,
                    dependencies,
                }));
        }
        Ok(())
    }
    pub fn session(&self, id: SessionId) -> Option<&Session> {
        self.sessions.get(&id)
    }
    pub fn drain_deltas(&mut self) -> impl Iterator<Item = WorldDelta> + '_ {
        self.deltas.drain(..)
    }
}

pub fn normalize_ckey(key: &str) -> String {
    key.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mutations_emit_ordered_semantic_deltas() {
        let mut world = World::default();
        let atom = world.spawn_atom("/mob/player", Some(Position::new(1, 2, 1)));
        world.move_atom(atom, Some(Position::new(2, 2, 1))).unwrap();
        assert!(matches!(
            world.drain_deltas().collect::<Vec<_>>().as_slice(),
            [WorldDelta::AtomCreated(_), WorldDelta::AtomMoved { .. }]
        ));
    }

    #[test]
    fn ckeys_are_normalized() {
        assert_eq!(normalize_ckey("Alice Smith_42"), "alicesmith42");
    }

    #[test]
    fn session_control_and_output_are_semantic_deltas() {
        let mut world = World::default();
        let session = world.join("Alice");
        let mob = world.spawn_atom("/mob", None);
        world.set_session_mob(session, Some(mob)).unwrap();
        world.output(Some(session), "info", "hello").unwrap();
        assert_eq!(world.session(session).unwrap().mob, Some(mob));
        let deltas = world.drain_deltas().collect::<Vec<_>>();
        assert!(matches!(deltas[2], WorldDelta::SessionMobChanged { .. }));
        assert!(matches!(deltas[3], WorldDelta::Output { .. }));
    }

    #[test]
    fn invalid_mob_assignment_is_atomic() {
        let mut world = World::default();
        let session = world.join("Alice");
        assert_eq!(
            world.set_session_mob(session, Some(AtomId(999))),
            Err(WorldError::UnknownAtom(AtomId(999)))
        );
        assert_eq!(world.session(session).unwrap().mob, None);
    }

    #[test]
    fn lifecycle_effects_are_ordered_and_guarded() {
        let mut world = World::default();
        assert_eq!(world.advance_tick(), Err(WorldError::NotRunning));
        world.start().unwrap();
        assert_eq!(world.advance_tick(), Ok(1));
        world.shutdown().unwrap();
        assert_eq!(world.lifecycle(), Lifecycle::Stopped);
        assert_eq!(
            world.drain_deltas().collect::<Vec<_>>(),
            vec![
                WorldDelta::Started,
                WorldDelta::TickAdvanced(1),
                WorldDelta::Shutdown
            ]
        );
    }
}
