//! What the verdigris binds need from the world they run in, as one narrow trait the world implements.
//!
//! The binds see three things of a world that a plain value cannot carry: turfs (a bind names a turf by its grid cell
//! and gets one back), the global variables (`SSair.gas_reactions`), and DM procs (`react`, `air_template`,
//! `handle_owner_label`, the error report). [`WorldAccess`] is that surface and nothing else; the host
//! (`host.rs`) turns it into `vg_host::Host` operations. The ecs world implements it ([`EcsWorldAccess`]) over the map
//! loader's turf table; the world rebuilt on the bvm interpreter implements it over its own objects and runs procs on its
//! own scheduler. Nothing in this crate reaches past the trait.

use std::sync::Mutex;

use bevy_ecs::prelude::{Entity, Resource, World};
use rustydream_ecs::{DmValue, map_loader};

/// A DM proc call a native made that nothing could answer at once (see [`WorldAccess::call_proc`]).
#[derive(Clone, Debug, PartialEq)]
pub struct PendingProcCall {
    /// `None` is a global proc.
    pub receiver: Option<DmValue>,
    pub name: String,
    pub args: Vec<DmValue>,
}

/// Calls queued by natives for the runtime's scheduler, oldest first. The scheduler drains it with
/// [`take_pending_calls`] each tick and starts each call as a fiber, the way DM's `process_atmos_callbacks` runs the
/// callbacks natives queued under BYOND.
#[derive(Resource, Default, Debug)]
pub struct PendingProcCalls(pub Vec<PendingProcCall>);

/// Drains the calls queued by natives.
pub fn take_pending_calls(world: &mut World) -> Vec<PendingProcCall> {
    world
        .get_resource_mut::<PendingProcCalls>()
        .map(|mut queue| std::mem::take(&mut queue.0))
        .unwrap_or_default()
}

/// The world as the natives see it.
pub trait WorldAccess: Send + Sync + 'static {
    /// `(maxx, maxy, maxz)`: the grid a turf reference's cell index is relative to
    /// (`cell = (x-1) + (y-1)*maxx + (z-1)*maxx*maxy`, the layout of verdigris' `GridDims`).
    fn grid(&self, world: &World) -> Option<[u32; 3]>;

    /// The turf at 1-based `(x, y, z)`.
    fn turf_entity(&self, world: &World, x: u32, y: u32, z: u32) -> Option<Entity>;

    /// The 1-based `(x, y, z)` of `entity` when it is a turf.
    fn turf_position(&self, world: &World, entity: Entity) -> Option<(u32, u32, u32)>;

    /// A global variable (`SSair`): what a read on the global reference sees.
    fn global_var(&self, world: &World, name: &str) -> Result<DmValue, String> {
        let _ = world;
        Err(format!("this world gives natives no access to the global variable `{name}`"))
    }

    /// Writes a global variable.
    fn set_global_var(&self, world: &mut World, name: &str, value: DmValue) -> Result<(), String> {
        let _ = (world, value);
        Err(format!("this world gives natives no access to the global variable `{name}`"))
    }

    /// Runs the DM proc `name` on `receiver` (`None`: the global proc) to completion and returns its result, when
    /// this world can run DM code from inside a native call. `None` means it cannot, and the caller falls back to
    /// queueing a global call or failing a receiver call by name.
    ///
    /// Runs inside a native, so the nested DM code may call natives again: the host keeps its id tables in the
    /// world's [`HostTables`](crate::HostTables) resource for the duration of the call.
    fn call_proc(
        &self,
        world: &mut World,
        receiver: Option<DmValue>,
        name: &str,
        args: &[DmValue],
    ) -> Option<Result<DmValue, String>> {
        let _ = (world, receiver, name, args);
        None
    }
}

/// The ecs runtime's world: turfs come from the map loader's table. The ecs VM cannot be re-entered from a native
/// call, so it runs no procs ([`WorldAccess::call_proc`] is `None`): a global call is queued as a
/// [`PendingProcCall`], a receiver call is an error naming the proc.
#[derive(Default)]
pub struct EcsWorldAccess {
    extent: Mutex<Option<(usize, [u32; 3])>>,
}

impl WorldAccess for EcsWorldAccess {
    fn grid(&self, world: &World) -> Option<[u32; 3]> {
        let (extent, count) = map_loader::turf_extent(world)?;
        let mut cached = self.extent.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((seen, dims)) = *cached {
            if seen == count {
                return Some(dims);
            }
        }
        *cached = Some((count, extent));
        Some(extent)
    }

    fn turf_entity(&self, world: &World, x: u32, y: u32, z: u32) -> Option<Entity> {
        map_loader::turf_at(world, x, y, z)
    }

    fn turf_position(&self, world: &World, entity: Entity) -> Option<(u32, u32, u32)> {
        map_loader::turf_coordinates(world, entity)
    }
}
