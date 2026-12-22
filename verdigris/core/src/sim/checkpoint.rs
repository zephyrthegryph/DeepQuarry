//! Resource handles and thread pools are rebuilt from the schema. Only
//! their values cross the checkpoint boundary.
use super::*;
use crate::field::{FieldKey, FieldKind, FieldState, Geom, GeomCmd};
use crate::owner::checkpoint::{DomainImage, SaveDomain};

impl Sim {
    pub(crate) fn save_domain<D: Domain>(&self, key: DomainKey<D>) -> SaveDomain<'_, D> {
        let world = self
            .world
            .as_ref()
            .expect("checkpoint requires an idle worker");
        let port = self.ports[key.index]
            .as_any()
            .downcast_ref()
            .expect("domain key");
        SaveDomain(port, world.resources.get(key.state))
    }

    pub(crate) fn restore_domain<D: Domain>(
        &mut self,
        key: DomainKey<D>,
        image: DomainImage<D::Value, D::Command>,
    ) -> Result<(), &'static str> {
        let world = self.world.as_mut().ok_or("busy checkpoint worker")?;
        let port = self.ports[key.index]
            .as_any_mut()
            .downcast_mut()
            .ok_or("wrong domain key")?;
        let state = world.resources.get_mut(key.state);
        crate::owner::checkpoint::install(port, state, image)?;
        world.prev[key.index] = crate::owner::checkpoint::previous(state);
        Ok(())
    }

    pub(crate) fn save_watch<D: Channels>(
        &mut self,
        key: DomainKey<D>,
    ) -> (&WatchPort<D>, crate::frame::Ref<'_, WatchState<D>>) {
        let world = self
            .world
            .as_ref()
            .expect("checkpoint requires an idle worker");
        let i = self.watch_of[key.index].expect("watch port");
        let e = self.watch_ports[i]
            .as_any_mut()
            .downcast_mut::<WatchPortEntry<D>>()
            .expect("watch schema");
        (&e.port, world.resources.get(e.state))
    }

    pub(crate) fn restore_watch<D: Channels>(
        &mut self,
        key: DomainKey<D>,
        data: (WatchPort<D>, WatchState<D>),
    ) -> Result<(), &'static str> {
        let world = self.world.as_mut().ok_or("busy watch worker")?;
        let i = self.watch_of[key.index].ok_or("missing watch port")?;
        let e = self.watch_ports[i]
            .as_any_mut()
            .downcast_mut::<WatchPortEntry<D>>()
            .ok_or("wrong watch schema")?;
        e.port = data.0;
        *world.resources.get_mut(e.state) = data.1;
        Ok(())
    }

    pub fn serialize_field<K, S>(
        &mut self,
        key: FieldKey<K>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        K: FieldKind + Channels,
        K::Value: serde::Serialize,
        K::Command: serde::Serialize,
        S: serde::Serializer,
    {
        use serde::ser::SerializeTuple;
        self.wait_for_frame();
        let mut out = serializer.serialize_tuple(5)?;
        out.serialize_element(&self.next_frame)?;
        out.serialize_element(&self.save_domain(key.cells))?;
        out.serialize_element(&self.save_domain(key.geometry))?;
        out.serialize_element(&*self.world.as_ref().unwrap().resources.get(key.state))?;
        let (port, state) = self.save_watch(key.cells);
        out.serialize_element(&(port, &*state))?;
        out.end()
    }

    pub fn restore_field<K: FieldKind + Channels>(
        &mut self,
        key: FieldKey<K>,
        image: FieldImage<K>,
    ) -> Result<(), &'static str> {
        self.wait_for_frame();
        self.next_frame = image.frame;
        self.restore_domain(key.cells, image.cells)?;
        self.restore_domain(key.geometry, image.geometry)?;
        *self.world.as_mut().unwrap().resources.get_mut(key.state) = image.state;
        self.restore_watch(key.cells, image.watches)
    }
}

#[derive(serde::Deserialize)]
#[serde(bound(
    deserialize = "K::Value: serde::Deserialize<'de>, K::Command: serde::Deserialize<'de>"
))]
pub struct FieldImage<K: FieldKind + Channels> {
    frame: u64,
    cells: DomainImage<K::Value, K::Command>,
    geometry: DomainImage<Geom, GeomCmd>,
    state: FieldState<K>,
    watches: (WatchPort<K>, WatchState<K>),
}
