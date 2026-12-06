//! Protocol-neutral DM appearance state.
//!
//! The wire protocol is deliberately not represented here. `AppearanceId` is
//! world-local, content-addressed identity which an encoder can map to its own
//! cache identifiers later.

use crate::{AtomId, SessionId};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AppearanceId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceKind {
    Icon,
    Generic,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceDependency {
    pub kind: ResourceKind,
    pub path: String,
}

impl ResourceDependency {
    pub fn icon(path: impl Into<String>) -> Self {
        Self {
            kind: ResourceKind::Icon,
            path: path.into(),
        }
    }
}

/// An immutable appearance snapshot is copied at assignment time. An atom
/// reference stays live and must be resolved again when that atom changes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VisualRef {
    Snapshot(AppearanceId),
    Atom(AtomId),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Appearance {
    pub icon: Option<String>,
    pub icon_state: Option<String>,
    pub direction: u8,
    pub color: Option<String>,
    pub alpha: u8,
    pub pixel_x: i32,
    pub pixel_y: i32,
    pub layer_bits: u32,
    pub plane: i32,
    pub opacity: bool,
    pub invisibility: u8,
    pub overlays: Vec<VisualRef>,
    pub underlays: Vec<VisualRef>,
    /// Resources referenced by filters or other state not modeled yet.
    pub declared_resources: BTreeSet<ResourceDependency>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            icon: None,
            icon_state: None,
            direction: 2,
            color: None,
            alpha: 255,
            pixel_x: 0,
            pixel_y: 0,
            layer_bits: 0.0_f32.to_bits(),
            plane: 0,
            opacity: false,
            invisibility: 0,
            overlays: Vec::new(),
            underlays: Vec::new(),
            declared_resources: BTreeSet::new(),
        }
    }
}

impl Appearance {
    pub fn layer(&self) -> f32 {
        f32::from_bits(self.layer_bits)
    }

    pub fn set_layer(&mut self, layer: f32) {
        self.layer_bits = layer.to_bits();
    }

    pub fn direct_resources(&self) -> BTreeSet<ResourceDependency> {
        let mut dependencies = self.declared_resources.clone();
        if let Some(icon) = &self.icon {
            dependencies.insert(ResourceDependency::icon(icon.clone()));
        }
        dependencies
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AppearanceDirty(pub u32);

impl AppearanceDirty {
    pub const ICON: u32 = 1 << 0;
    pub const ICON_STATE: u32 = 1 << 1;
    pub const DIRECTION: u32 = 1 << 2;
    pub const COLOR: u32 = 1 << 3;
    pub const ALPHA: u32 = 1 << 4;
    pub const OFFSET: u32 = 1 << 5;
    pub const LAYER: u32 = 1 << 6;
    pub const PLANE: u32 = 1 << 7;
    pub const VISIBILITY: u32 = 1 << 8;
    pub const OVERLAYS: u32 = 1 << 9;
    pub const UNDERLAYS: u32 = 1 << 10;
    pub const RESOURCES: u32 = 1 << 11;

    pub fn contains(self, flag: u32) -> bool {
        self.0 & flag != 0
    }

    pub fn between(old: &Appearance, new: &Appearance) -> Self {
        let mut bits = 0;
        if old.icon != new.icon {
            bits |= Self::ICON;
        }
        if old.icon_state != new.icon_state {
            bits |= Self::ICON_STATE;
        }
        if old.direction != new.direction {
            bits |= Self::DIRECTION;
        }
        if old.color != new.color {
            bits |= Self::COLOR;
        }
        if old.alpha != new.alpha {
            bits |= Self::ALPHA;
        }
        if old.pixel_x != new.pixel_x || old.pixel_y != new.pixel_y {
            bits |= Self::OFFSET;
        }
        if old.layer_bits != new.layer_bits {
            bits |= Self::LAYER;
        }
        if old.plane != new.plane {
            bits |= Self::PLANE;
        }
        if old.opacity != new.opacity || old.invisibility != new.invisibility {
            bits |= Self::VISIBILITY;
        }
        if old.overlays != new.overlays {
            bits |= Self::OVERLAYS;
        }
        if old.underlays != new.underlays {
            bits |= Self::UNDERLAYS;
        }
        if old.direct_resources() != new.direct_resources() {
            bits |= Self::RESOURCES;
        }
        Self(bits)
    }
}

#[derive(Default)]
pub struct AppearanceStore {
    next_id: u64,
    by_value: BTreeMap<Appearance, AppearanceId>,
    by_id: BTreeMap<AppearanceId, Appearance>,
}

impl AppearanceStore {
    pub fn intern(&mut self, value: Appearance) -> AppearanceId {
        if let Some(id) = self.by_value.get(&value) {
            return *id;
        }
        let id = AppearanceId(self.next_id);
        self.next_id += 1;
        self.by_value.insert(value.clone(), id);
        self.by_id.insert(id, value);
        id
    }

    pub fn get(&self, id: AppearanceId) -> Option<&Appearance> {
        self.by_id.get(&id)
    }

    pub fn dependencies(&self, id: AppearanceId) -> Option<AppearanceDependencies> {
        let appearance = self.get(id)?;
        let mut result = AppearanceDependencies {
            resources: appearance.direct_resources(),
            live_atoms: BTreeSet::new(),
            snapshots: BTreeSet::new(),
        };
        let mut pending = appearance
            .overlays
            .iter()
            .chain(&appearance.underlays)
            .cloned()
            .collect::<Vec<_>>();
        while let Some(reference) = pending.pop() {
            match reference {
                VisualRef::Atom(atom) => {
                    result.live_atoms.insert(atom);
                }
                VisualRef::Snapshot(snapshot) if result.snapshots.insert(snapshot) => {
                    if let Some(nested) = self.get(snapshot) {
                        result.resources.extend(nested.direct_resources());
                        pending.extend(nested.overlays.iter().chain(&nested.underlays).cloned());
                    }
                }
                VisualRef::Snapshot(_) => {}
            }
        }
        Some(result)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppearanceDependencies {
    pub resources: BTreeSet<ResourceDependency>,
    pub live_atoms: BTreeSet<AtomId>,
    pub snapshots: BTreeSet<AppearanceId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppearanceAssignment {
    pub atom: AtomId,
    pub session: Option<SessionId>,
    pub from: AppearanceId,
    pub to: AppearanceId,
    pub dirty: AppearanceDirty,
    pub dependencies: AppearanceDependencies,
}
