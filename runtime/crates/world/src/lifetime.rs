//! Durable DM identity and logical lifetime state.
//!
//! These identifiers are world-owned slot/generation pairs. They deliberately
//! do not expose or derive from an ECS entity representation.

use std::collections::{BTreeSet, VecDeque};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DmReference {
    slot: u64,
    generation: u32,
}

impl DmReference {
    pub const fn slot(self) -> u64 {
        self.slot
    }
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WeakDmReference(DmReference);

impl WeakDmReference {
    pub const fn new(reference: DmReference) -> Self {
        Self(reference)
    }
    pub const fn reference(self) -> DmReference {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DmReferenceValue {
    Null,
    Reference(DmReference),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelToken {
    reference: DmReference,
}

impl DelToken {
    pub const fn reference(self) -> DmReference {
        self.reference
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeginDel {
    Started(DelToken),
    Reentrant,
    AlreadyDeleted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceState {
    Live,
    RunningDel,
    LogicallyDeleted,
    Stale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reclaimed<T> {
    pub reference: DmReference,
    pub value: T,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifetimeError {
    UnknownReference(DmReference),
    DelNotRunning(DmReference),
    CapacityExhausted,
}

impl fmt::Display for LifetimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownReference(reference) => {
                write!(f, "unknown or stale DM reference {reference:?}")
            }
            Self::DelNotRunning(reference) => write!(f, "Del is not running for {reference:?}"),
            Self::CapacityExhausted => f.write_str("DM reference slot capacity exhausted"),
        }
    }
}

impl std::error::Error for LifetimeError {}

#[derive(Clone, Debug)]
enum SlotState<T> {
    Vacant,
    Live(T),
    RunningDel(T),
    LogicallyDeleted(T),
    Retired,
}

#[derive(Clone, Debug)]
struct Slot<T> {
    generation: u32,
    state: SlotState<T>,
}

#[derive(Clone, Debug)]
pub struct ReferenceTable<T> {
    slots: Vec<Slot<T>>,
    free: BTreeSet<u64>,
    cleanup: VecDeque<DmReference>,
}

impl<T> Default for ReferenceTable<T> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: BTreeSet::new(),
            cleanup: VecDeque::new(),
        }
    }
}

impl<T> ReferenceTable<T> {
    pub fn allocate(&mut self, value: T) -> Result<DmReference, LifetimeError> {
        if let Some(slot_index) = self.free.pop_first() {
            let slot = &mut self.slots[slot_index as usize];
            debug_assert!(matches!(slot.state, SlotState::Vacant));
            slot.state = SlotState::Live(value);
            return Ok(DmReference {
                slot: slot_index,
                generation: slot.generation,
            });
        }
        let slot = u64::try_from(self.slots.len()).map_err(|_| LifetimeError::CapacityExhausted)?;
        self.slots.push(Slot {
            generation: 1,
            state: SlotState::Live(value),
        });
        Ok(DmReference {
            slot,
            generation: 1,
        })
    }

    pub fn state(&self, reference: DmReference) -> ReferenceState {
        match self.matching_slot(reference).map(|slot| &slot.state) {
            Some(SlotState::Live(_)) => ReferenceState::Live,
            Some(SlotState::RunningDel(_)) => ReferenceState::RunningDel,
            Some(SlotState::LogicallyDeleted(_)) => ReferenceState::LogicallyDeleted,
            _ => ReferenceState::Stale,
        }
    }

    /// Resolve while live or while its own Del callback is executing.
    pub fn resolve(&self, reference: DmReference) -> Option<&T> {
        match &self.matching_slot(reference)?.state {
            SlotState::Live(value) | SlotState::RunningDel(value) => Some(value),
            _ => None,
        }
    }

    pub fn resolve_mut(&mut self, reference: DmReference) -> Option<&mut T> {
        match &mut self.matching_slot_mut(reference)?.state {
            SlotState::Live(value) | SlotState::RunningDel(value) => Some(value),
            _ => None,
        }
    }

    pub fn upgrade(&self, weak: WeakDmReference) -> Option<DmReference> {
        self.resolve(weak.0).map(|_| weak.0)
    }

    pub fn is_truthy(&self, value: DmReferenceValue) -> bool {
        matches!(value, DmReferenceValue::Reference(reference) if self.resolve(reference).is_some())
    }

    /// DM equality boundary: logically deleted and stale references compare as
    /// null; two live references compare by their complete durable identity.
    pub fn dm_equal(&self, left: DmReferenceValue, right: DmReferenceValue) -> bool {
        match (self.normalize(left), self.normalize(right)) {
            (Some(left), Some(right)) => left == right,
            (None, None) => true,
            _ => false,
        }
    }

    pub fn begin_del(&mut self, reference: DmReference) -> Result<BeginDel, LifetimeError> {
        let slot = self
            .matching_slot_mut(reference)
            .ok_or(LifetimeError::UnknownReference(reference))?;
        let state = std::mem::replace(&mut slot.state, SlotState::Retired);
        slot.state = match state {
            SlotState::Live(value) => SlotState::RunningDel(value),
            SlotState::RunningDel(value) => {
                slot.state = SlotState::RunningDel(value);
                return Ok(BeginDel::Reentrant);
            }
            SlotState::LogicallyDeleted(value) => {
                slot.state = SlotState::LogicallyDeleted(value);
                return Ok(BeginDel::AlreadyDeleted);
            }
            other => {
                slot.state = other;
                return Err(LifetimeError::UnknownReference(reference));
            }
        };
        Ok(BeginDel::Started(DelToken { reference }))
    }

    pub fn finish_del(&mut self, token: DelToken) -> Result<(), LifetimeError> {
        let slot = self
            .matching_slot_mut(token.reference)
            .ok_or(LifetimeError::UnknownReference(token.reference))?;
        let state = std::mem::replace(&mut slot.state, SlotState::Retired);
        match state {
            SlotState::RunningDel(value) => slot.state = SlotState::LogicallyDeleted(value),
            other => {
                slot.state = other;
                return Err(LifetimeError::DelNotRunning(token.reference));
            }
        }
        self.cleanup.push_back(token.reference);
        Ok(())
    }

    pub fn pending_cleanup(&self) -> usize {
        self.cleanup.len()
    }

    pub fn reclaim_next(&mut self) -> Option<Reclaimed<T>> {
        let reference = self.cleanup.pop_front()?;
        let slot = self.matching_slot_mut(reference)?;
        let state = std::mem::replace(&mut slot.state, SlotState::Retired);
        let SlotState::LogicallyDeleted(value) = state else {
            slot.state = state;
            return None;
        };
        if slot.generation == u32::MAX {
            slot.state = SlotState::Retired;
        } else {
            slot.generation += 1;
            slot.state = SlotState::Vacant;
            self.free.insert(reference.slot);
        }
        Some(Reclaimed { reference, value })
    }

    fn normalize(&self, value: DmReferenceValue) -> Option<DmReference> {
        match value {
            DmReferenceValue::Null => None,
            DmReferenceValue::Reference(reference) => self.resolve(reference).map(|_| reference),
        }
    }

    fn matching_slot(&self, reference: DmReference) -> Option<&Slot<T>> {
        self.slots
            .get(reference.slot as usize)
            .filter(|slot| slot.generation == reference.generation)
    }

    fn matching_slot_mut(&mut self, reference: DmReference) -> Option<&mut Slot<T>> {
        self.slots
            .get_mut(reference.slot as usize)
            .filter(|slot| slot.generation == reference.generation)
    }
}
