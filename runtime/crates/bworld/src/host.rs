//! Stage 4: `Host` over the world store, what the interpreter calls for
//! everything that touches objects, the map and the outside.
//!
//! Anything not implemented returns an error naming it and is counted in
//! `World::gaps`; nothing returns a made-up success. The few visual-only
//! built-ins (`flick`, `animate`) have nothing to draw on a server without
//! clients: they are counted under `note:` and do nothing.

use std::sync::Arc;

use rustydream_bvm::ops;
use rustydream_bvm::{DmList, FieldSlot, Host, HostResult, ListId, ListStore, Name, ObjId, Value};
use rustydream_image::{Operand, TypeId};

use crate::world::{BI_LOC, BI_TYPE, BI_WORLD_MAXX, BI_WORLD_MAXY, BI_WORLD_MAXZ, BI_WORLD_TIME, BI_X, BI_Y, BI_Z, BUILTIN_SLOT, Kind, LOG_OBJ, WORLD_KEY, WORLD_OBJ, World};

pub const NORTH: i32 = 1;
pub const SOUTH: i32 = 2;
pub const EAST: i32 = 4;
pub const WEST: i32 = 8;

/// The vars an appearance carries that `image(template)`, `x.appearance` and `x.appearance = y` copy (the lists are copied apart).
const APPEARANCE_VARS: [&[u8]; 20] = [
    b"icon", b"icon_state", b"dir", b"layer", b"plane", b"pixel_x", b"pixel_y", b"pixel_w", b"pixel_z", b"color", b"alpha", b"transform",
    b"blend_mode", b"appearance_flags", b"invisibility", b"mouse_opacity", b"name", b"maptext", b"render_source", b"render_target",
];

fn dir_delta(d: i32) -> (i32, i32) {
    let dx = if d & EAST != 0 { 1 } else if d & WEST != 0 { -1 } else { 0 };
    let dy = if d & NORTH != 0 { 1 } else if d & SOUTH != 0 { -1 } else { 0 };
    (dx, dy)
}

fn num(v: &Value) -> Option<f32> {
    v.as_num()
}

impl World {
    /// Drop the later copies of an object a `vis_contents` list holds twice (host corpus `vis_contents_unique`).
    pub(crate) fn vis_dedupe(&mut self, l: ListId) {
        let Some(list) = self.lists.get(l) else { return };
        let mut seen = std::collections::HashSet::new();
        let dupes: Vec<usize> = list
            .items
            .iter()
            .enumerate()
            .filter(|(_, v)| match v {
                Value::Obj(o) => !seen.insert(*o),
                _ => false,
            })
            .map(|(i, _)| i)
            .collect();
        if let Some(mut list) = self.lists.get_mut(l) {
            for i in dupes.into_iter().rev() {
                list.remove_at(i);
            }
        }
    }

    fn is_obj_of(&self, v: &Value, root: Option<TypeId>) -> bool {
        matches!(v, Value::Obj(o) if self.is_type(*o, root))
    }

    /// The IterLoad category of an object (the interpreter's `category_of`): mob 1, obj 2, turf 32, area 256, another movable 2, else 0.
    fn loop_category(&self, o: ObjId) -> u32 {
        let r = self.roots;
        if self.is_type(o, r.mob) {
            1
        } else if self.is_type(o, r.obj) || self.is_type(o, r.movable) {
            2
        } else if self.is_type(o, r.turf) {
            32
        } else if self.is_type(o, r.area) {
            256
        } else {
            0
        }
    }

    /// The atoms `in world`, in DreamDaemon's order: mobs, then objs (and other movables), then areas, then turfs, each kind in
    /// creation order (host corpus `world_iter_kind_order`). A boot's world scan initializes in this order, so a compiled map's
    /// landmarks run before its turfs (Southern Cross: the `map_data` landmark on deck 3 links the decks before the open turfs
    /// of decks 2 and 3 check the level below). `mask`: the loop's categories (`loop_category`), 0 for every atom.
    fn world_atoms(&self, mask: u32) -> Vec<Value> {
        let mut kinds: [Vec<Value>; 5] = Default::default();
        for i in 2..self.objects.len() {
            let ob = &self.objects[i];
            if ob.deleted || !ob.ty.is_some_and(|t| self.roots.atom.is_some_and(|a| self.types.is_a(t, a))) {
                continue;
            }
            let cat = self.loop_category(ObjId(i as u32));
            if mask != 0 && cat & mask == 0 {
                continue;
            }
            let k = match cat {
                1 => 0,
                2 => 1,
                256 => 2,
                32 => 3,
                _ => 4,
            };
            kinds[k].push(Value::Obj(ObjId(i as u32)));
        }
        let mut out = Vec::with_capacity(kinds.iter().map(Vec::len).sum());
        for k in kinds {
            out.extend(k);
        }
        out
    }

    fn empty_list(&mut self) -> Value {
        Value::List(self.lists.alloc_items(Vec::new()))
    }

    /// What an object's `contents` holds: its own contents, and for an area each turf followed by what stands on it (not what that holds;
    /// host corpus `area_contents_order`, `contents_list_procs`).
    pub(crate) fn contents_items(&self, o: ObjId) -> Vec<Value> {
        let own = &self.obj(o).contents;
        if !self.is_type(o, self.roots.area) {
            return own.iter().map(|c| Value::Obj(*c)).collect();
        }
        let mut items = Vec::with_capacity(own.len());
        for &t in own {
            items.push(Value::Obj(t));
            items.extend(self.obj(t).contents.iter().map(|c| Value::Obj(*c)));
        }
        items
    }

    fn contents_value(&mut self, o: ObjId) -> Value {
        if let Some(l) = self.obj(o).contents_list.filter(|l| self.contents_fresh.get(&o).is_some_and(|n| self.lists.get(*l).is_some_and(|x| x.len() == *n))) {
            return Value::List(l);
        }
        let items: Vec<Value> = self.contents_items(o);
        // Only an area's list is kept between reads (building it walks every turf); any other is small and built each time.
        if self.is_type(o, self.roots.area) {
            self.contents_fresh.insert(o, items.len());
        }
        match self.obj(o).contents_list {
            Some(l) if self.lists.get(l).is_some() => {
                if let Some(mut list) = self.lists.get_mut(l) {
                    list.set_all(DmList::from_items(items));
                }
                Value::List(l)
            }
            _ => {
                let l = self.lists.alloc_items(items);
                // The object keeps the list it hands out (released when the object goes).
                self.lists.rc.inc_list(l);
                self.obj_mut(o).contents_list = Some(l);
                self.contents_owner.insert(l, o);
                Value::List(l)
            }
        }
    }

    /// The objects' places follow an edited `contents` list (`A.contents += T`, `A.contents.Add(T)`): an item that is not inside moves in (a
    /// turf only into an area), a movable no longer listed moves to a null loc.
    pub(crate) fn contents_write_back(&mut self, obj: ObjId, l: ListId) -> HostResult<()> {
        let wanted: Vec<ObjId> =
            self.lists.get(l).map(|x| x.items.iter().filter_map(|v| if let Value::Obj(o) = v { Some(*o) } else { None }).collect()).unwrap_or_default();
        let is_area = self.is_type(obj, self.roots.area);
        for o in wanted.iter().copied() {
            // Already inside, or (an area's list) standing on one of its turfs.
            if self.obj(o).loc == Some(obj) || o == obj || self.obj(o).loc.is_some_and(|l| self.obj(l).loc == Some(obj) && self.obj(l).pos[2] != 0) {
                continue;
            }
            let turf = self.obj(o).pos[2] != 0;
            if turf && !is_area || !turf && is_area {
                return Err("contents: a turf goes only into an area and only a turf goes into one".into());
            }
            self.relocate(o, Some(obj));
        }
        let wanted: std::collections::HashSet<ObjId> = wanted.into_iter().collect();
        let gone: Vec<ObjId> = self.obj(obj).contents.iter().copied().filter(|c| !wanted.contains(c)).collect();
        for o in gone {
            if self.obj(o).pos[2] == 0 {
                self.relocate(o, None);
            }
        }
        Ok(())
    }

    /// `obj.vars`: a list of the variable names whose element reads and writes
    /// go to the object (the interpreter checks `DmList::vars_of`).
    fn vars_value(&mut self, o: ObjId) -> Value {
        if let Some(l) = self.obj(o).vars_list {
            if self.lists.get(l).is_some_and(|x| x.vars_of == Some(o)) {
                return Value::List(l);
            }
        }
        let mut names = Vec::new();
        if let Some(ty) = self.obj(o).ty {
            for i in 0..self.types.info(ty).vars.len() {
                let id = self.types.info(ty).vars[i].0;
                names.push(self.text_value(id));
            }
            // Variables declared `global` on the type or an ancestor are listed too (the global-variables holder's
            // globals are all of this kind).
            for t in self.chain(ty) {
                for i in 0..self.types.info(t).static_decls.len() {
                    let id = self.types.info(t).static_decls[i];
                    names.push(self.text_value(id));
                }
            }
        }
        let mut list = DmList::from_items(names);
        list.vars_of = Some(o);
        let l = self.lists.alloc(list);
        // The list holds its object (`ListStore::alloc` counts `vars_of`: host corpus `lt_views`).
        self.obj_mut(o).vars_list = Some(l);
        Value::List(l)
    }

    fn world_get(&mut self, name: &Name<'_>) -> Value {
        let t = name.text;
        match t {
            b"time" => Value::Num(self.time),
            b"tick_usage" => Value::Num(self.tick_usage()),
            b"cpu" => Value::Num(self.last_tick_usage),
            b"realtime" => Value::Num(self.realtime_now() as f32),
            b"timeofday" => Value::Num((self.realtime_now() % 864_000.0) as f32),
            b"tick_lag" => Value::Num(self.image.world.tick_lag_ms as f32 / 100.0),
            b"fps" => Value::Num(if self.image.world.tick_lag_ms == 0 { 10.0 } else { 1000.0 / self.image.world.tick_lag_ms as f32 }),
            // The compiled icon size: a number when square (32 unless the program sets it), else "WxH" (test
            // `all_robot_sprites_must_be_valid`; host corpus `world_icon_size`). A runtime write wins.
            b"icon_size" => {
                if let Some(v) = self.world_vars.get(&name.id) {
                    return v.clone();
                }
                let [w, h, _] = self.image.world.icon_dimensions_format;
                let (w, h) = (if w == 0 { 32 } else { w }, if h == 0 { 32 } else { h });
                if w == h { Value::Num(f32::from(w)) } else { Value::text(&format!("{w}x{h}")) }
            }
            b"maxx" => Value::Num(f32::from(self.dims[0])),
            b"maxy" => Value::Num(f32::from(self.dims[1])),
            b"maxz" => Value::Num(f32::from(self.dims[2])),
            b"log" => Value::Obj(LOG_OBJ),
            b"contents" => {
                let all = self.contents(&Value::Obj(WORLD_OBJ)).unwrap_or_default();
                match self.obj(WORLD_OBJ).contents_list {
                    Some(l) if self.lists.get(l).is_some() => {
                        if let Some(mut list) = self.lists.get_mut(l) {
                            list.set_all(DmList::from_items(all));
                        }
                        Value::List(l)
                    }
                    _ => {
                        let l = self.lists.alloc_items(all);
                        self.lists.rc.inc_list(l);
                        self.obj_mut(WORLD_OBJ).contents_list = Some(l);
                        Value::List(l)
                    }
                }
            }
            // The compiled `world.view` word: a radius (a number) up to 255, else width in the high byte and height in the low
            // byte, read as the text "WxH" (`view = "15x15"`). A runtime write wins.
            b"view" => {
                if let Some(v) = self.world_vars.get(&name.id) {
                    return v.clone();
                }
                let w = self.image.world.view_dimensions;
                let (wide, high) = (w >> 8, w & 0xff);
                if (w as i16) <= 255 {
                    // A word under 256 is a square's side (the implicit default a world that never sets `view` carries reads
                    // as 2 on DreamDaemon: host corpus `world_view_reads_radius`): the radius is half of it.
                    Value::Num(f32::from(((w as i16).max(1) - 1) / 2))
                } else if wide == high && wide % 2 == 1 {
                    // A square odd view is stored as its side whether written `7` or "15x15", and reads as the radius
                    // (DreamDaemon: `range = world.view` with view = "15x15" passes an isnum() check).
                    Value::Num(f32::from((wide - 1) / 2))
                } else {
                    Value::text(&format!("{wide}x{high}"))
                }
            }
            b"hub" => match self.image.world.hub {
                Some(h) => self.text_value(h),
                None => Value::Null,
            },
            b"hub_password" => match self.image.world.hub_password {
                Some(h) => self.text_value(h),
                None => Value::Null,
            },
            // No network listener: no address, port 0.
            b"address" | b"internet_address" => Value::Null,
            b"port" => Value::Num(self.net.as_ref().map_or(0.0, |n| f32::from(n.port))),
            b"byond_version" => Value::Num(516.0),
            b"byond_build" => Value::Num(1683.0),
            b"version" => Value::Num(self.image.world.version as f32),
            b"mob" => self.image.world.default_mob.map_or(Value::Null, |t| self.type_value(t)),
            b"turf" => self.image.world.default_turf.map_or(Value::Null, |t| self.type_value(t)),
            b"area" => self.image.world.default_area.map_or(Value::Null, |t| self.type_value(t)),
            b"name" => match self.image.world.name {
                Some(n) => self.text_value(n),
                None => Value::Null,
            },
            b"params" => {
                if let Some(v) = self.world_vars.get(&name.id) {
                    return v.clone();
                }
                let mut list = DmList::default();
                let pairs = self.params.clone();
                for (k, v) in pairs {
                    list.push_assoc(Value::text(&k), Value::text(&v));
                }
                let id = self.lists.alloc(list);
                self.lists.rc.inc_list(id);
                if let Some(old) = self.world_vars.insert(name.id, Value::List(id)) {
                    self.lists.rc.dec(&old);
                }
                Value::List(id)
            }
            _ => {
                if let Some(v) = self.world_vars.get(&name.id) {
                    return v.clone();
                }
                // Builtin world variables with a fixed value on a server that has no
                // network, profiler or tick meter. Each read is counted.
                let default = match t {
                    b"status" | b"host" => Some(Value::text("")),
                    b"map_cpu" | b"sleep_offline" => Some(Value::Num(0.0)),
                    b"loop_checks" | b"visibility" => Some(Value::Num(1.0)),
                    _ => None,
                };
                match default {
                    Some(v) => {
                        self.gap(format!("note: world.{} read as its constant default", String::from_utf8_lossy(t)));
                        v
                    }
                    None => {
                        self.gap(format!("world var read, never set: world.{}", String::from_utf8_lossy(t)));
                        Value::Null
                    }
                }
            }
        }
    }

    fn real_get(&mut self, o: ObjId, name: &Name<'_>) -> Value {
        // An atom's `visibility` reads 1 while `invisibility` is 0, else 0, even where a type redeclares it with another default
        // (host corpus `visibility_boolean`).
        if name.id == self.names.builtin.visibility && self.is_type(o, self.roots.atom) {
            let inv = self.real_get(o, &Name { id: self.names.builtin.invisibility, text: b"invisibility" });
            return Value::Num(if inv.truthy() { 0.0 } else { 1.0 });
        }
        let ty = self.obj(o).ty;
        if let Some(ty) = ty {
            if let Some(slot) = self.var_slot(ty, name.id) {
                return self.obj(o).slot(slot).cloned().unwrap_or(Value::Null);
            }
        }
        let b = self.names.builtin;
        if name.id == b.loc {
            return self.obj(o).loc.map_or(Value::Null, Value::Obj);
        }
        if name.id == b.x || name.id == b.y || name.id == b.z {
            // An area's coordinates are its first turf in map order (lowest z, then y, then x); null while it has none (host corpus
            // `area_coords`: an alarm compares its area origin's z with a console's levels).
            if self.is_type(o, self.roots.area) {
                let first = self.obj(o).contents.iter().map(|t| self.obj(*t).pos).filter(|p| p[2] != 0).min_by_key(|p| (p[2], p[1], p[0]));
                let Some(p) = first else { return Value::Null };
                let i = if name.id == b.x { 0 } else if name.id == b.y { 1 } else { 2 };
                return Value::Num(f32::from(p[i]));
            }
            let c = self.coords(o).unwrap_or([0; 3]);
            let i = if name.id == b.x { 0 } else if name.id == b.y { 1 } else { 2 };
            return Value::Num(f32::from(c[i]));
        }
        if name.id == b.contents {
            return self.contents_value(o);
        }
        if name.id == b.type_ {
            return ty.map_or(Value::Null, |t| self.type_value(t));
        }
        if name.id == b.vars {
            return self.vars_value(o);
        }
        if name.id == b.parent_type {
            return ty.and_then(|t| self.types.info(t).parent).map_or(Value::Null, |p| self.type_value(p));
        }
        let appearance_list = matches!(name.text, b"overlays" | b"underlays" | b"vis_contents" | b"filters")
            && ty.is_some_and(|t| self.roots.atom.is_some_and(|a| self.types.is_a(t, a)) || self.roots.image.is_some_and(|i| self.types.is_a(t, i)));
        if let Some(i) = self.obj(o).extra.iter().position(|e| e.0 == name.id) {
            let v = self.obj(o).extra[i].1.clone();
            if !(appearance_list && v.is_null()) {
                return v;
            }
            // `filters = null` (update_filters) empties the list: it reads as an empty list again (host corpus `census_filters_cleared`).
            let (_, old) = self.obj_mut(o).extra.remove(i);
            self.lists.rc.dec(&old);
        }
        // An atom's (or image's) appearance lists are never null in BYOND: `underlays -= x` on a fresh turf works. The list is
        // made on first read and kept as the object's own.
        if appearance_list {
            let l = self.lists.alloc(DmList::default());
            self.lists.rc.inc_list(l);
            if name.text == b"vis_contents" {
                self.vis_lists.insert(l, o);
            }
            self.obj_mut(o).extra.push((name.id, Value::List(l)));
            return Value::List(l);
        }
        let atom_like = ty.is_some_and(|t| self.roots.atom.is_some_and(|a| self.types.is_a(t, a)) || self.roots.image.is_some_and(|i| self.types.is_a(t, i)));
        // `x.vis_locs`: a new list of the atoms and images whose `vis_contents` hold `x` (an object's destroy walks it to leave
        // every vis_contents: interim_particle_parent_cleanup/attached; host corpus `vis_locs_owners`). Not stored: it is
        // computed from the vis_contents lists on each read, owners by object id.
        if atom_like && name.text == b"vis_locs" {
            let mut owners: Vec<ObjId> = Vec::new();
            for (l, owner) in self.vis_lists.iter() {
                if self.lists.get(*l).is_some_and(|x| x.items.iter().any(|v| matches!(v, Value::Obj(i) if *i == o)))
                    && self.objects.get(owner.0 as usize).is_some_and(|x| !x.freed && x.extra.iter().any(|e| matches!(e.1, Value::List(y) if y == *l)))
                {
                    owners.push(*owner);
                }
            }
            owners.sort_unstable_by_key(|x| x.0);
            owners.dedup();
            let items = owners.into_iter().map(Value::Obj).collect();
            return Value::List(self.lists.alloc_items(items));
        }
        // `x.appearance` is a snapshot: a new image holding the look as it is now (host corpus `appearance_snapshot`;
        // iconstate2appearance() reuses one static image for every text overlay).
        if atom_like && name.text == b"appearance" {
            return match self.appearance_snapshot(o) {
                Ok(v) => v,
                Err(e) => {
                    self.gap(format!("appearance read: {e}"));
                    Value::Null
                }
            };
        }
        // `transform` reads as an identity matrix until set (host corpus `census_atom_transform_default`): a new one per read, as
        // DreamDaemon's appearance read gives (the atom does not keep it: one /matrix per atom was 190 k datums after boot).
        if atom_like && name.text == b"transform" {
            if let Ok(m) = self.matrix_new([1.0, 0.0, 0.0, 0.0, 1.0, 0.0]) {
                return m;
            }
        }
        // `verbs`: the type's verbs, its own first and then each ancestor's (an override once), made on first read and kept as
        // the object's own (`census_atom_verbs_list`, `verbs_hold_type_verbs`; sys_grants: `/mob/verb/observe in H.verbs`).
        if atom_like && name.text == b"verbs" {
            let mut items: Vec<Value> = Vec::new();
            let mut names: Vec<rustydream_image::StrId> = Vec::new();
            let mut t = ty;
            while let Some(tt) = t {
                let def = &self.image.types[tt.index()];
                for &p in def.verbs.iter() {
                    let pname = self.image.procs.get(p.index()).and_then(|d| d.name);
                    if pname.is_some_and(|n| names.contains(&n)) {
                        continue;
                    }
                    if let Some(n) = pname {
                        names.push(n);
                    }
                    items.push(Value::Proc(p));
                }
                t = def.parent;
            }
            let l = self.lists.alloc_items(items);
            self.lists.rc.inc_list(l);
            self.obj_mut(o).extra.push((name.id, Value::List(l)));
            return Value::List(l);
        }
        // `locs` of a movable: the turfs it covers, its loc when that is a turf (`census_movable_locs`); a new list per read.
        if name.text == b"locs" && self.is_obj_of(&Value::Obj(o), self.roots.movable) {
            let items: Vec<Value> = match self.obj(o).loc {
                Some(l) if self.is_obj_of(&Value::Obj(l), self.roots.turf) => vec![Value::Obj(l)],
                _ => Vec::new(),
            };
            return Value::List(self.lists.alloc_items(items));
        }
        // A builtin never written: BYOND's default for it is null/0. Counted so
        // the list of builtin variables the game reads is visible.
        self.gap(format!("note: read of builtin/undeclared var `{}` (null)", String::from_utf8_lossy(name.text)));
        Value::Null
    }
}

/// The generated bodies' helpers, instantiated once for the world here (`rustydream_bvm::aot::Ops`, aot-6): the shard crates
/// call them through this table instead of each compiling its own copy.
impl rustydream_bvm::aot::AotHost for World {
    // Inline: a body's call through the table is one load of the static's address, not a call into bworld first (0.29 s of
    // the full-width boot was this call).
    #[inline]
    fn aot_ops() -> &'static rustydream_bvm::aot::Ops<World> {
        static OPS: rustydream_bvm::aot::Ops<World> = rustydream_bvm::aot_ops!(World);
        &OPS
    }
}

impl Host for World {
    #[inline]
    fn lists(&mut self) -> &mut ListStore {
        &mut self.lists
    }

    /// Generated native bodies (`rustydream_bvm::aot`, installed by `Runner::new` when built with the `aot` feature).
    #[inline(always)]
    fn aot_body(&self, vm: &rustydream_bvm::Vm, proc: rustydream_image::ProcId) -> Option<rustydream_bvm::aot::NativeBody<Self>> {
        vm.aot_body::<Self>(proc)
    }

    fn world(&self) -> ObjId {
        WORLD_OBJ
    }

    fn type_of(&self, obj: ObjId) -> Option<TypeId> {
        self.objects.get(obj.0 as usize).and_then(|o| o.ty)
    }

    fn new_object(&mut self, ty: TypeId) -> HostResult<ObjId> {
        let obj = self.create_object(ty);
        // The defaults are in place already (`create_object`); writing them would also register a default `tag`. Opacity and
        // luminosity need no sight update: the object is not placed yet.
        let i = ty.index();
        if self.default_tag.len() <= i {
            self.default_tag.resize(i + 1, None);
        }
        let tagged = match self.default_tag[i] {
            Some(b) => b,
            None => {
                let b = self.var_slot(ty, self.names.builtin.tag).is_some_and(|slot| self.obj(obj).slot(slot).is_some_and(|t| !t.is_null()));
                self.default_tag[i] = Some(b);
                b
            }
        };
        if tagged {
            if let Some(slot) = self.var_slot(ty, self.names.builtin.tag) {
                let tag = self.obj(obj).slot(slot).cloned().unwrap_or(Value::Null);
                if !tag.is_null() {
                    self.register_tag(obj, &tag);
                }
            }
        }
        Ok(obj)
    }

    fn new_object_has_defaults(&self) -> bool {
        true
    }

    fn delete_object(&mut self, obj: ObjId) -> HostResult<()> {
        let Some(o) = self.objects.get(obj.0 as usize) else { return Err("del of a bad object".into()) };
        if o.deleted || !matches!(o.kind, Kind::Real) {
            return Ok(());
        }
        // `del(client)`: the connection closes; the next net poll runs the rest of the logout (`client::logout`).
        if let Some(i) = self.clients.conns.iter().position(|c| c.obj == obj) {
            if self.net.as_ref().is_some_and(|n| n.trace) {
                eprintln!("[net] c{} del client: closing the connection", self.clients.conns[i].connection.0);
            }
            self.send_client(i, RuntimeServerCommand::Disconnect);
            let connection = self.clients.conns[i].connection;
            // The deleted client's vars read null from here on: its mob is kept for the logout.
            let mob = crate::client::var(self, obj, b"mob");
            self.clients.kicked.push((connection, mob));
        }
        self.relocate(obj, None);
        self.walks.remove(&obj.0);
        self.contents_fresh.remove(&obj);
        let inside: Vec<ObjId> = std::mem::take(&mut self.obj_mut(obj).contents);
        for c in inside {
            // Each leaves the deleted container (which held it).
            self.obj_mut(c).loc = None;
            self.lists.rc.dec_obj(c);
        }
        // What it held is let go of; the record stays (references read null) until nothing names it, then the reclaim step
        // frees it (`free_object`).
        self.release_places(obj);
        self.obj_mut(obj).deleted = true;
        Ok(())
    }

    fn collects(&self) -> bool {
        true
    }

    fn collectable(&self, obj: ObjId) -> bool {
        // A real object not on the map and holding nothing in its contents (a container's contents name it by their `loc`).
        // Turfs and areas are the map's.
        self.objects.get(obj.0 as usize).is_some_and(|o| {
            matches!(o.kind, Kind::Real) && !o.freed && o.loc.is_none() && o.contents.is_empty() && o.pos[2] == 0 && o.ty.is_some_and(|t| !self.roots.area.is_some_and(|a| self.types.is_a(t, a)))
        }) && obj != WORLD_OBJ
    }

    fn free_object(&mut self, obj: ObjId) {
        if !self.databases.is_empty() && self.objects.get(obj.0 as usize).is_some_and(|o| !o.freed && matches!(o.kind, Kind::Real)) {
            self.database_forget(obj);
        }
        let Some(o) = self.objects.get(obj.0 as usize) else { return };
        if o.freed || !matches!(o.kind, Kind::Real) {
            return;
        }
        if !o.deleted {
            self.release_places(obj);
        }
        if let Some(key) = if self.appearance_of.is_empty() { None } else { self.appearance_of.remove(&obj) } {
            if self.appearances.get(&key) == Some(&obj) {
                self.appearances.remove(&key);
            }
        }
        let o = self.obj_mut(obj);
        o.deleted = true;
        o.freed = true;
        o.ty = None;
        o.pre = u32::MAX;
        o.contents = Vec::new();
        self.free_ids.push(obj.0);
    }

    fn is_free(&self, obj: ObjId) -> bool {
        self.objects.get(obj.0 as usize).is_some_and(|o| o.freed)
    }

    fn list_freed(&mut self, l: ListId) {
        // Its id is reused for another list: it is no longer a vis_contents list.
        self.vis_lists.remove(&l);
        if let Some(o) = self.contents_owner.remove(&l) {
            if self.objects.get(o.0 as usize).is_some_and(|x| x.contents_list == Some(l)) {
                self.obj_mut(o).contents_list = None;
            }
        }
        if let Some(o) = self.lists.get(l).and_then(|x| x.vars_of) {
            if self.objects.get(o.0 as usize).is_some_and(|x| x.vars_list == Some(l)) {
                self.obj_mut(o).vars_list = None;
            }
        }
    }

    fn get_var(&mut self, obj: ObjId, name: Name<'_>) -> HostResult<Value> {
        let Some(o) = self.objects.get(obj.0 as usize) else { return Err("variable of a bad object".into()) };
        if o.deleted {
            return Err(format!("read of {} on a deleted object", String::from_utf8_lossy(name.text)));
        }
        Ok(match o.kind {
            Kind::World => self.world_get(&name),
            Kind::Log => {
                self.gap(format!("read of world.log.{}", String::from_utf8_lossy(name.text)));
                Value::Null
            }
            Kind::Real => self.real_get(obj, &name),
            Kind::Filter(ref params) => params.iter().find(|p| p.0 == name.text).map_or(Value::Null, |p| p.1.clone()),
            Kind::Savefile(id) => match self.savefile_get(id, name.text) {
                Some(v) => v,
                None => {
                    self.gap(format!("read of savefile var `{}`", String::from_utf8_lossy(name.text)));
                    Value::Null
                }
            },
            Kind::File(_) | Kind::SavefileNode(..) | Kind::Icon(_) => {
                self.gap(format!("read of var `{}` on a file, savefile or icon value", String::from_utf8_lossy(name.text)));
                Value::Null
            }
        })
    }

    fn field_slot(&mut self, obj: ObjId, name: rustydream_image::StrId) -> Option<FieldSlot> {
        let o = self.objects.get(obj.0 as usize)?;
        if o.deleted {
            return None;
        }
        let b = self.names.builtin;
        let builtin = |id: u32, lo: u32, hi: u32| Some(FieldSlot { lo, hi, slot: BUILTIN_SLOT | id, plain_write: false });
        match o.kind {
            Kind::Real => {}
            Kind::World => {
                return match self.image.string(name) {
                    b"time" => builtin(BI_WORLD_TIME, WORLD_KEY, WORLD_KEY),
                    b"maxx" => builtin(BI_WORLD_MAXX, WORLD_KEY, WORLD_KEY),
                    b"maxy" => builtin(BI_WORLD_MAXY, WORLD_KEY, WORLD_KEY),
                    b"maxz" => builtin(BI_WORLD_MAXZ, WORLD_KEY, WORLD_KEY),
                    _ => None,
                };
            }
            _ => return None,
        }
        let ty = o.ty?;
        // The plain stored variables, by the rule the generator's direct field sites use too (`TypeTable::stored_field`:
        // `visibility` is a view of `invisibility`, never a stored field; the writes with side effects are not plain).
        if let Some(f) = self.types.stored_field(&self.names, ty, name) {
            return Some(FieldSlot { lo: f.lo, hi: f.hi, slot: f.slot, plain_write: f.plain_write });
        }
        // An area's x, y and z are its first turf's (`real_get`); never the cached coordinate read (gravity generator update_areas
        // reads `A.z` in a loop; host corpus `area_coords_cached`).
        if (name == b.x || name == b.y || name == b.z) && self.roots.area.is_some_and(|a| self.types.is_a(ty, a)) {
            return None;
        }
        // Built-ins `real_get` computes from the object itself, read by id (never written through the cache).
        let id = if name == b.loc {
            BI_LOC
        } else if name == b.x {
            BI_X
        } else if name == b.y {
            BI_Y
        } else if name == b.z {
            BI_Z
        } else if name == b.type_ {
            BI_TYPE
        } else {
            return None;
        };
        let (lo, hi) = self.builtin_guard(ty, name);
        builtin(id, lo, hi)
    }

    fn type_key(&self, ty: TypeId) -> Option<u32> {
        (ty.index() < self.types.types.len()).then(|| self.types.info(ty).pre)
    }

    #[inline]
    fn slot_read(&self, obj: ObjId, lo: u32, hi: u32, slot: u32) -> Option<Value> {
        let o = self.objects.get(obj.0 as usize)?;
        if o.pre < lo || o.pre > hi || o.deleted {
            return None;
        }
        if slot < BUILTIN_SLOT {
            return o.slot(slot as usize).cloned();
        }
        Some(match slot & !BUILTIN_SLOT {
            BI_LOC => o.loc.map_or(Value::Null, Value::Obj),
            BI_X | BI_Y | BI_Z => {
                let c = if o.pos[2] != 0 { o.pos } else { self.coords(obj).unwrap_or([0; 3]) };
                Value::Num(f32::from(c[((slot & !BUILTIN_SLOT) - BI_X) as usize]))
            }
            BI_TYPE => self.type_value(o.ty?),
            BI_WORLD_TIME => Value::Num(self.time),
            BI_WORLD_MAXX => Value::Num(f32::from(self.dims[0])),
            BI_WORLD_MAXY => Value::Num(f32::from(self.dims[1])),
            BI_WORLD_MAXZ => Value::Num(f32::from(self.dims[2])),
            _ => return None,
        })
    }

    #[inline]
    fn slot_write(&mut self, obj: ObjId, lo: u32, hi: u32, slot: u32, value: Value) -> Result<(), Value> {
        match self.objects.get(obj.0 as usize) {
            Some(o) if slot < BUILTIN_SLOT && o.pre >= lo && o.pre <= hi && !o.deleted && (slot as usize) < o.slot_count() => {
                self.set_slot(obj, slot as usize, value);
                Ok(())
            }
            _ => Err(value),
        }
    }

    #[inline]
    fn slot_get(&self, obj: ObjId, slot: u32) -> Option<Value> {
        let o = self.objects.get(obj.0 as usize)?;
        if o.deleted || slot >= BUILTIN_SLOT {
            return None;
        }
        o.slot(slot as usize).cloned()
    }

    #[inline]
    fn slot_put(&mut self, obj: ObjId, slot: u32, value: Value) -> Result<(), Value> {
        match self.objects.get(obj.0 as usize) {
            Some(o) if slot < BUILTIN_SLOT && !o.deleted && (slot as usize) < o.slot_count() => {
                self.set_slot(obj, slot as usize, value);
                Ok(())
            }
            _ => Err(value),
        }
    }

    fn set_var(&mut self, obj: ObjId, name: Name<'_>, value: Value) -> HostResult<()> {
        if let Some(Kind::Savefile(id)) = self.objects.get(obj.0 as usize).map(|o| &o.kind) {
            let id = *id;
            if self.savefile_set(id, name.text, &value) {
                return Ok(());
            }
        }
        let Some(o) = self.objects.get(obj.0 as usize) else { return Err("variable of a bad object".into()) };
        match o.kind {
            Kind::World => {
                // `world.maxz = n` past the current top makes the new levels (BYOND fills them with `world.turf` in `world.area`).
                if name.text == b"maxz" {
                    let want = value.as_num().unwrap_or(0.0);
                    if want > f32::from(self.dims[2]) && want <= 1000.0 {
                        self.grow_z(want as u16);
                    } else if want < f32::from(self.dims[2]) {
                        self.gap("world.maxz lowered: levels are not removed");
                    }
                    return Ok(());
                }
                // Raising `maxx`/`maxy` grows the grid (`world_size_grow_for_templates()` at world/New); lowering is not done.
                if name.text == b"maxx" || name.text == b"maxy" {
                    let x = name.text == b"maxx";
                    let have = if x { self.dims[0] } else { self.dims[1] };
                    let want = value.as_num().unwrap_or(0.0);
                    if want > f32::from(have) && want <= 4096.0 {
                        let w = want as u16;
                        if x { self.grow_xy(w, self.dims[1]) } else { self.grow_xy(self.dims[0], w) }
                    } else if want < f32::from(have) {
                        self.gap(format!("world.{} lowered: the grid is not shrunk", String::from_utf8_lossy(name.text)));
                    }
                    return Ok(());
                }
                self.lists.rc.inc(&value);
                if let Some(old) = self.world_vars.insert(name.id, value) {
                    self.lists.rc.dec(&old);
                }
                return Ok(());
            }
            Kind::Log => {
                self.gap("write to world.log.<var>");
                return Ok(());
            }
            Kind::Real => {}
            Kind::Filter(_) => {
                let text = name.text.to_vec();
                self.lists.rc.inc(&value);
                let mut old = Value::Null;
                if let Kind::Filter(params) = &mut self.obj_mut(obj).kind {
                    match params.iter_mut().find(|p| p.0 == text) {
                        Some(p) => old = std::mem::replace(&mut p.1, value),
                        None => params.push((text, value)),
                    }
                }
                self.lists.rc.dec(&old);
                return Ok(());
            }
            Kind::File(_) | Kind::Savefile(_) | Kind::SavefileNode(..) | Kind::Icon(_) => {
                return Err(format!("variable {} of a file, savefile or icon value cannot be set", String::from_utf8_lossy(name.text)));
            }
        }
        if o.deleted {
            return Err(format!("write of {} on a deleted object", String::from_utf8_lossy(name.text)));
        }
        // `x.appearance = y` copies y's look onto x (host corpus `appearance_snapshot`).
        if name.text == b"appearance" && self.is_appearance_holder(obj) {
            if let Value::Obj(from) = value {
                return self.appearance_copy(from, obj);
            }
            if value.is_null() {
                return Ok(());
            }
        }
        // `transform = null` (light cones reset with `transform = initial(transform)`) leaves an identity matrix, as DreamDaemon
        // reads it back (host corpus `transform_set_null`).
        let value = if value.is_null() && name.text == b"transform" && self.is_appearance_holder(obj) {
            self.matrix_new([1.0, 0.0, 0.0, 0.0, 1.0, 0.0])?
        } else {
            value
        };
        // An /icon written to an atom's or an image's `icon` is stored as a cache resource (`istype(A.icon, /icon)` is false
        // after; host corpus `image_template`; test `preview_async_matches_getflaticon`).
        let value = if name.id == self.names.builtin.icon && self.is_appearance_holder(obj) { self.appearance_icon_value(value)? } else { value };
        // `visibility = v` on an atom sets `invisibility` to 0 when v is true, else 1 (host corpus `visibility_boolean`; test
        // `interim_rune_visibility_endings`).
        if name.id == self.names.builtin.visibility && self.is_type(obj, self.roots.atom) {
            let inv = Name { id: self.names.builtin.invisibility, text: b"invisibility" };
            return self.set_var(obj, inv, Value::Num(if value.truthy() { 0.0 } else { 1.0 }));
        }
        // `color = "text"` stores the normalised colour and sets `alpha` from the alpha digits (host corpus `color_text_normalised`).
        let value = match &value {
            Value::Str(t) if name.id == self.names.builtin.color && self.is_appearance_holder(obj) => {
                let (stored, alpha) = crate::icons::color_var_text(t);
                if let Some(a) = alpha {
                    let alpha_name = self.names.builtin.alpha;
                    self.set_var(obj, Name { id: alpha_name, text: b"alpha" }, Value::Num(f32::from(a)))?;
                }
                stored.unwrap_or(Value::Null)
            }
            _ => value,
        };
        let Some(o) = self.objects.get(obj.0 as usize) else { return Err("variable of a bad object".into()) };
        if let Some(ty) = o.ty {
            if let Some(slot) = self.var_slot(ty, name.id) {
                if name.id == self.names.builtin.tag {
                    self.register_tag(obj, &value);
                }
                let sight = name.id == self.names.builtin.opacity || name.id == self.names.builtin.luminosity;
                self.set_slot(obj, slot, value);
                if sight {
                    self.sight_touch(obj);
                }
                return Ok(());
            }
        }
        let b = self.names.builtin;
        if name.id == b.loc {
            let to = match value {
                Value::Obj(l) => Some(l),
                Value::Null => None,
                other => return Err(format!("loc set to {}", other.kind_name())),
            };
            // An image's loc is the atom it is attached to, not a container: it is in no contents list (host corpus
            // `image_loc_not_contents`; image_anchor's `I.loc = A` left the image in the turf, and every later move off that
            // turf called Uncrossed() on it).
            if self.types.by_path("/image").is_some_and(|i| self.is_obj_of(&Value::Obj(obj), Some(i))) {
                self.attach_loc(obj, to);
                return Ok(());
            }
            // A loc that is the object itself or inside it is refused: the object stays where it is (host corpus `loc_cycle`; a
            // containment cycle made onTransitZ() recurse over contents forever in test round2_cracker_pull_request).
            let mut up = to;
            let mut hops = 0;
            while let Some(u) = up {
                if u == obj {
                    return Ok(());
                }
                hops += 1;
                if hops > 4096 {
                    break;
                }
                up = self.objects.get(u.0 as usize).and_then(|o| o.loc);
            }
            self.relocate(obj, to);
            return Ok(());
        }
        if name.id == b.x || name.id == b.y || name.id == b.z {
            let c = self.coords(obj).unwrap_or([0; 3]);
            let n = num(&value).unwrap_or(0.0) as i32;
            let (x, y, z) = (i32::from(c[0]), i32::from(c[1]), i32::from(c[2]));
            let (x, y, z) = if name.id == b.x { (n, y, z) } else if name.id == b.y { (x, n, z) } else { (x, y, n) };
            let to = self.turf_at(x, y, z);
            self.relocate(obj, to);
            return Ok(());
        }
        // `A.contents += x` / `-= x` (`assign_area` moves a turf into an area that way): the augmented assignment changes the
        // contents list in place and writes it back; the changes move the objects (a turf only into an area, a removed movable
        // to a null loc).
        if name.id == b.contents && matches!(value, Value::List(l) if self.obj(obj).contents_list == Some(l)) {
            let Value::List(l) = value else { unreachable!() };
            return self.contents_write_back(obj, l);
        }
        // `vis_contents += x` writes the list back: it holds each object once (host corpus `vis_contents_unique`; the vis
        // overlay cache hands one overlay out twice and remove_vis_overlay takes it off once).
        if name.text == b"vis_contents" && self.is_appearance_holder(obj) {
            if let Value::List(l) = value {
                self.vis_lists.insert(l, obj);
                self.vis_dedupe(l);
            }
        }
        if name.id == b.contents || name.id == b.type_ || name.id == b.parent_type {
            return Err(format!("variable {} is read-only", String::from_utf8_lossy(name.text)));
        }
        if name.id == b.tag {
            self.register_tag(obj, &value);
        }
        self.set_extra(obj, name.id, value);
        Ok(())
    }

    fn initial_var(&mut self, obj: ObjId, name: Name<'_>) -> HostResult<Value> {
        let Some(ty) = self.type_of(obj) else { return Ok(Value::Null) };
        match self.types.var_default(ty, name.id).copied() {
            Some(c) => Ok(self.const_value(&c)),
            // `type` and `parent_type` never change: their initial value is the current one (host corpus
            // `census_initial_of_vars_entry`).
            None if name.id == self.names.builtin.type_ || name.id == self.names.builtin.parent_type => Ok(self.real_get(obj, &name)),
            // An atom's initial `transform` is a new identity matrix (host corpus `transform_set_null`).
            None if name.text == b"transform" && self.is_appearance_holder(obj) => self.matrix_new([1.0, 0.0, 0.0, 0.0, 1.0, 0.0]),
            // An atom's `visibility` with no declared default starts at 1 (host corpus `initial_visibility`).
            None if name.id == self.names.builtin.visibility && self.is_type(obj, self.roots.atom) => Ok(Value::Num(1.0)),
            None => Ok(Value::Null),
        }
    }

    fn builtin_var_names(&mut self, obj: ObjId) -> Vec<Vec<u8>> {
        // DreamDaemon 516's order (host corpus `vars_atom_*`): each kind lists its own block and the atom block in a fixed
        // order, `tag`, `type`, `parent_type` and `vars` inside the atom block. Every name is listed whether or not the type
        // gives it a value (`desc`, `icon_state`: a variants() row checks `"icon_state" in D.vars` before it writes).
        const ATOM: &[&str] = &[
            "type", "parent_type", "tag", "name", "desc", "suffix", "text", "icon", "icon_state", "overlays", "underlays", "dir",
            "visibility", "luminosity", "opacity", "density", "layer", "gender", "mouse_over_pointer", "mouse_drag_pointer",
            "mouse_drop_pointer", "mouse_drop_zone", "verbs", "vars", "contents", "invisibility", "infra_luminosity", "pixel_x",
            "pixel_y", "mouse_opacity", "pixel_z", "override", "maptext", "maptext_width", "maptext_height", "transform", "alpha",
            "color", "blend_mode", "appearance", "maptext_x", "maptext_y", "plane", "appearance_flags", "pixel_w", "filters",
            "render_source", "render_target", "icon_w", "icon_z",
        ];
        const MOVABLE: &[&str] = &[
            "animate_movement", "loc", "x", "y", "z", "screen_loc", "pixel_step_size", "bounds", "locs", "step_x", "step_y",
            "step_size", "bound_x", "bound_y", "bound_width", "bound_height", "glide_size", "vis_contents", "vis_locs", "vis_flags",
            "particles", "pixloc",
        ];
        const MOB_HEAD: &[&str] =
            &["loc", "x", "y", "z", "sight", "client", "group", "ckey", "key", "see_in_dark", "see_invisible", "see_infrared"];
        const MOB_TAIL: &[&str] = &[
            "pixel_step_size", "animate_movement", "screen_loc", "bounds", "locs", "step_x", "step_y", "step_size", "bound_x",
            "bound_y", "bound_width", "bound_height", "glide_size", "vis_contents", "vis_locs", "vis_flags", "particles", "pixloc",
        ];
        const TURF: &[&str] = &["loc", "x", "y", "z", "vis_contents", "vis_locs", "vis_flags", "pixloc"];
        const AREA: &[&str] = &["pixloc"];
        const IMAGE: &[&str] =
            &["animate_movement", "loc", "x", "y", "z", "screen_loc", "pixel_step_size", "glide_size", "vis_contents"];
        let Some(ty) = self.type_of(obj) else { return Vec::new() };
        let is = |r: Option<TypeId>| r.is_some_and(|a| self.types.is_a(ty, a));
        let blocks: &[&[&str]] = if is(self.roots.mob) {
            &[ATOM, MOB_HEAD, MOB_TAIL]
        } else if is(self.roots.movable) {
            &[MOVABLE, ATOM]
        } else if is(self.roots.turf) {
            &[TURF, ATOM]
        } else if is(self.roots.area) {
            &[AREA, ATOM]
        } else if is(self.roots.atom) {
            &[ATOM]
        } else if self.roots.image.is_some_and(|i| self.types.is_a(ty, i)) {
            &[IMAGE, ATOM]
        } else {
            return Vec::new();
        };
        blocks.iter().flat_map(|b| b.iter()).map(|n| n.as_bytes().to_vec()).collect()
    }

    fn operator(&mut self, op: u32, a: &Value, b: &Value) -> HostResult<Value> {
        if let Some(r) = self.matrix_operator(op, a, b) {
            return r;
        }
        if let Some(r) = self.icon_operator(op, a, b) {
            return r;
        }
        Err("host: operator on objects is not supported".into())
    }

    fn list_proc_first(&mut self, l: ListId, name: &[u8], args: &[Value]) -> Option<HostResult<Value>> {
        // `A.contents.Add(x)` / `.Remove(x)` (the map reader adds each turf to its area that way): the objects move at once, without
        // comparing the whole list (an area of a new z-level holds 65,536 turfs).
        if !matches!(name, b"Add" | b"Remove") {
            return None;
        }
        let o = self.contents_owner.get(&l).copied().filter(|o| self.obj(*o).contents_list == Some(l))?;
        let is_area = self.is_type(o, self.roots.area);
        let mut items: Vec<Value> = Vec::new();
        for a in args {
            match a {
                Value::List(x) => items.extend(self.lists.get(*x).map(|x| x.items.clone()).unwrap_or_default()),
                other => items.push(other.clone()),
            }
        }
        let mut removed = 0;
        for v in &items {
            let Value::Obj(x) = v else { continue };
            let x = *x;
            let turf = self.obj(x).pos[2] != 0;
            if name == b"Add" {
                let inside = self.obj(x).loc == Some(o) || self.obj(x).loc.is_some_and(|t| is_area && self.obj(t).loc == Some(o) && self.obj(t).pos[2] != 0);
                if inside || x == o {
                    continue;
                }
                if turf != is_area {
                    return Some(Err("contents: a turf goes only into an area and only a turf goes into one".into()));
                }
                let fresh = self.contents_fresh.contains_key(&o);
                self.relocate(x, Some(o));
                if let Some(mut list) = self.lists.get_mut(l) {
                    list.push(v.clone());
                }
                if is_area {
                    let on: Vec<Value> = self.obj(x).contents.iter().map(|c| Value::Obj(*c)).collect();
                    if let Some(mut list) = self.lists.get_mut(l) {
                        for c in on {
                            list.push(c);
                        }
                    }
                }
                if fresh {
                    let n = self.lists.get(l).map_or(0, |x| x.len());
                    self.contents_fresh.insert(o, n);
                }
            } else if self.obj(x).loc == Some(o) && !turf {
                removed += 1;
                let fresh = self.contents_fresh.contains_key(&o);
                self.relocate(x, None);
                if let Some(mut list) = self.lists.get_mut(l) {
                    if let Some(i) = list.items.iter().position(|y| matches!(y, Value::Obj(z) if *z == x)) {
                        list.remove_at(i);
                    }
                }
                if fresh {
                    let n = self.lists.get(l).map_or(0, |x| x.len());
                    self.contents_fresh.insert(o, n);
                }
            }
        }
        // `Add` gives null, `Remove` whether anything went (as the interpreter's list procs do).
        Some(Ok(if name == b"Add" { Value::Null } else { Value::Num(if removed > 0 { 1.0 } else { 0.0 }) }))
    }

    fn list_changed(&mut self, l: ListId) -> HostResult<()> {
        if self.vis_lists.contains_key(&l) {
            self.vis_dedupe(l);
            return Ok(());
        }
        match self.contents_owner.get(&l).copied() {
            Some(o) if self.obj(o).contents_list == Some(l) => {
                self.contents_fresh.remove(&o);
                self.contents_write_back(o, l)
            }
            _ => Ok(()),
        }
    }

    fn in_without_element(&mut self, container: &Value, item: &Value) -> bool {
        let Value::Obj(i) = item else { return false };
        let owner = match container {
            Value::Obj(o) => Some(*o),
            Value::List(l) => self.contents_owner.get(l).copied().filter(|o| self.obj(*o).contents_list == Some(*l)),
            _ => None,
        };
        let Some(owner) = owner else { return false };
        self.objects.get(i.0 as usize).is_some_and(|x| !x.deleted && x.loc == Some(owner))
            && self.types.by_path("/image").is_some_and(|img| self.is_obj_of(item, Some(img)))
    }

    fn objects_equivalent(&mut self, a: ObjId, b: ObjId) -> Option<bool> {
        if !(self.is_matrix(&Value::Obj(a)) && self.is_matrix(&Value::Obj(b))) {
            return None;
        }
        Some(matches!((self.matrix_read(a), self.matrix_read(b)), (Ok(x), Ok(y)) if x == y))
    }

    fn operator_assign(&mut self, op: u32, a: &Value, b: &Value) -> Option<HostResult<Value>> {
        self.icon_operator_assign(op, a, b)
    }

    fn type_initial(&mut self, ty: TypeId, name: Name<'_>) -> Option<Value> {
        // `initial(typed.parent_type)` / `initial(typed.type)` of a path (`type_parent_of()`: the declare checker walks a type's
        // ancestors with it; host corpus `census_parent_type_initial`).
        if name.id == self.names.builtin.parent_type {
            return Some(self.types.info(ty).parent.map_or(Value::Null, |p| self.type_value(p)));
        }
        if name.id == self.names.builtin.type_ {
            return Some(self.type_value(ty));
        }
        let c = self.types.var_default(ty, name.id).copied()?;
        Some(self.const_value(&c))
    }

    fn obj_text(&mut self, obj: ObjId) -> Vec<u8> {
        // A client prints its key, as on DreamDaemon (`"[client]"`; the game's `Invalid argument: client: ...` messages).
        if self.clients.conns.iter().any(|c| c.obj == obj) {
            if let Value::Str(s) = crate::client::var(self, obj, b"key") {
                return s.to_vec();
            }
        }
        let o = self.obj(obj);
        match o.kind {
            Kind::World => return b"world".to_vec(),
            Kind::Log => return b"world.log".to_vec(),
            Kind::Real => {}
            Kind::File(ref p) => return p.clone(),
            Kind::Savefile(_) | Kind::SavefileNode(..) => return b"savefile".to_vec(),
            Kind::Icon(_) => return b"icon".to_vec(),
            Kind::Filter(_) => return b"filter".to_vec(),
        }
        if let Some(ty) = o.ty {
            if let Some(slot) = self.var_slot(ty, self.names.builtin.name) {
                if let Some(Value::Str(s)) = o.slot(slot) {
                    return s.to_vec();
                }
            }
            return self.image.string(self.image.types[ty.index()].path).to_vec();
        }
        Vec::new()
    }

    fn res_text(&mut self, res: rustydream_image::ResId) -> Option<Vec<u8>> {
        self.path_of(&Value::Res(res)).filter(|p| !p.is_empty())
    }

    fn file_length(&mut self, v: &Value) -> Option<Value> {
        match v {
            Value::Obj(o) => match &self.obj(*o).kind {
                Kind::File(p) => Some(std::fs::metadata(String::from_utf8_lossy(p).as_ref()).map_or(Value::Null, |m| Value::Num(m.len() as f32))),
                _ => None,
            },
            Value::Res(_) => Some(Value::Num(self.resource_bytes(v).map_or(0.0, |b| b.len() as f32))),
            _ => None,
        }
    }

    fn output(&mut self, target: &Value, _value: &Value, text: &[u8]) -> HostResult<()> {
        match target {
            Value::Obj(o) if matches!(self.obj(*o).kind, Kind::World | Kind::Log) => {
                // `world << 'file.ogg'` and `world << sound(...)` play on every client and write nothing to the log
                // (`fixtures/byond-516/sound_file_dd.sh`; the game's `SEND_SOUND(world, ...)` round-start announcement).
                if matches!(self.obj(*o).kind, Kind::World) {
                    let is_sound_datum = match _value {
                        Value::Obj(v) => self.types.by_path("/sound").is_some_and(|t| self.obj(*v).ty.is_some_and(|vt| self.types.is_a(vt, t))),
                        _ => false,
                    };
                    let file = if is_sound_datum { None } else { self.sound_file_of(_value) };
                    if is_sound_datum || file.is_some() {
                        for i in 0..self.clients.conns.len() {
                            let command = match (&file, _value) {
                                (Some(path), _) => self.sound_file_command(path.clone()),
                                (None, Value::Obj(v)) => self.sound_command(*v),
                                _ => continue,
                            };
                            self.send_client(i, command);
                        }
                        return Ok(());
                    }
                }
                // `world << x` also reaches every connected client (`world.log << x` only the log).
                if matches!(self.obj(*o).kind, Kind::World) {
                    for i in 0..self.clients.conns.len() {
                        self.send_client(i, client_text(text));
                    }
                }
                self.log_lines += 1;
                if self.echo_log {
                    println!("world.log: [{:.2}s cpu={:.2}s t{}] {}", crate::run::epoch().elapsed().as_secs_f64(), crate::run::thread_cpu_secs(), self.time, String::from_utf8_lossy(text));
                }
                // The native-call counters' boot table (`ext.rs`).
                if self.ext.prof.is_some() && text.starts_with(b"Initializations complete") {
                    self.ext_report("boot");
                }
                // `BWORLD_STATE_DIGEST`: a system's init line asks for a digest (the runner takes it after the slice: `digest.rs`).
                if let Some(d) = self.digest.as_mut() {
                    d.note_log(text);
                }
                // `BVM_PROFILE=1`: a system's init line closes a profile window (the runner prints it: run.rs `profile_windows`).
                if self.profile_windows {
                    if let Some(rest) = text.strip_prefix(b"System ") {
                        if let Some(at) = rest.windows(15).position(|w| w == b" initialized in") {
                            self.profile_marks.push(String::from_utf8_lossy(&rest[..at]).into_owned());
                        }
                    }
                    // The end of init closes a window too (the boot profile's last init window, `stackdump.rs`).
                    if text.starts_with(b"Initializations complete") {
                        self.profile_marks.push("_init_complete".into());
                    }
                }
                if let Some(c) = self.log_capture.as_mut() {
                    // Each write is one line, newlines inside it included: an empty text is an empty line and a text ending
                    // in a newline is followed by one (host corpus `profile_sendmaps_json`, `fcopy_rsc_file`).
                    c.extend(String::from_utf8_lossy(text).split('\n').map(|l| l.trim_end_matches('\r').to_string()));
                }
                Ok(())
            }
            Value::Obj(o) if matches!(self.obj(*o).kind, Kind::SavefileNode(..) | Kind::Savefile(_)) => {
                self.savefile_write(*o, _value);
                Ok(())
            }
            Value::Obj(o) if matches!(self.obj(*o).kind, Kind::File(_)) => {
                use std::io::Write;
                let Kind::File(p) = self.obj(*o).kind.clone() else { unreachable!() };
                let path = String::from_utf8_lossy(&p).into_owned();
                // The folders on the way are made (`investigate_log` writes data/investigate/<subject>.html into a folder nothing
                // made; host corpus `file_output_makes_folders`). Each output is a line: the text and a newline.
                if let Some(dir) = std::path::Path::new(&path).parent().filter(|d| !d.as_os_str().is_empty()) {
                    let _ = std::fs::create_dir_all(dir);
                }
                std::fs::OpenOptions::new().create(true).append(true).open(&path).and_then(|mut f| f.write_all(&text_file_write(&[text, b"\n"].concat()))).map_err(|e| format!("{path}: {e}"))
            }
            Value::Obj(o) => {
                // `<< 'file.ogg'` plays the file (DreamDaemon's own form, `World::sound_file_command`), it is not text.
                if let Some(path) = self.sound_file_of(_value) {
                    if let Some(i) = self.client_conn_of(*o) {
                        let command = self.sound_file_command(path);
                        self.send_client(i, command);
                    }
                    return Ok(());
                }
                // `<< sound(...)` is not text: a sound command to the client (`World::sound_command`).
                if let Value::Obj(v) = _value {
                    if self.types.by_path("/sound").is_some_and(|t| self.obj(*v).ty.is_some_and(|vt| self.types.is_a(vt, t))) {
                        if let Some(i) = self.client_conn_of(*o) {
                            let command = self.sound_command(*v);
                            self.send_client(i, command);
                        }
                        return Ok(());
                    }
                }
                // A client, or a mob a client plays: incoming text on that connection (`client.rs`).
                match self.client_conn_of(*o) {
                    Some(i) => self.send_client(i, client_text(text)),
                    None => self.gap("note: output to a mob or client nobody plays dropped"),
                }
                Ok(())
            }
            // `null << x` (a pilot slot that is empty) does nothing, as on DreamDaemon (host corpus `output_to_null_and_list`).
            Value::Null => Ok(()),
            // `L << x` outputs once to each distinct item of the list (a list naming world.log twice writes one line).
            Value::List(l) => {
                let items = self.lists.get(*l).map(|x| x.items.clone()).unwrap_or_default();
                let mut done: Vec<Value> = Vec::new();
                for item in &items {
                    if matches!(item, Value::List(_)) || done.iter().any(|d| d.dm_eq(item)) {
                        continue;
                    }
                    done.push(item.clone());
                    self.output(item, _value, text)?;
                }
                Ok(())
            }
            other => Err(format!("output to a {} is not supported", other.kind_name())),
        }
    }

    fn new_prim(&mut self, prim: u8, args: &[Value]) -> HostResult<Option<Value>> {
        self.new_file_prim(prim, args)
    }

    /// `new /image(icon, loc, icon_state, layer, dir)`, positional or named.
    fn new_builtin_args(&mut self, obj: ObjId, pos: &[Value], named: &[(Vec<u8>, Value)]) -> HostResult<()> {
        let image_ty = self.roots.image.ok_or("new /image: the program has no /image type")?;
        self.image_init(obj, image_ty, pos.to_vec(), named.to_vec());
        Ok(())
    }

    fn call_proc(&mut self, receiver: &Value, name: &[u8], args: &[Value]) -> HostResult<Option<Value>> {
        if matches!(receiver, Value::Obj(o) if *o == WORLD_OBJ) {
            match name {
                // `world.GetConfig("env", name)` reads the process environment.
                b"GetConfig" => {
                    return Ok(Some(match (args.first(), args.get(1)) {
                        (Some(Value::Str(set)), Some(Value::Str(key))) if &set[..] == b"env" => {
                            match std::env::var(&*String::from_utf8_lossy(key)) {
                                Ok(v) => Value::text(&v),
                                Err(_) => Value::Null,
                            }
                        }
                        (Some(Value::Str(set)), _) => {
                            self.gap(format!("world.GetConfig({}): only the env set is implemented (null)", String::from_utf8_lossy(set)));
                            Value::Null
                        }
                        _ => Value::Null,
                    }));
                }
                // `OpenPort(port)` starts the listener (`net.rs`): 1 when the world listens afterwards, 0 when it cannot.
                b"OpenPort" => {
                    let port = args.first().cloned().unwrap_or(Value::Null);
                    return Ok(Some(Value::Num(crate::net::open_port(self, &port))));
                }
                // The log is written as it is produced.
                b"Flush" => return Ok(Some(Value::Null)),
                // `world.Profile()` on a world that does not override it: the built-in (`call_parent`).
                b"Profile" => return self.call_parent(receiver, name, args).map(Some),
                // `world.SetConfig("env", name, value)` sets a process environment variable.
                b"SetConfig" => {
                    return match (args.first(), args.get(1), args.get(2)) {
                        (Some(Value::Str(set)), Some(Value::Str(key)), value) if &set[..] == b"env" => {
                            let key = String::from_utf8_lossy(key).into_owned();
                            // SAFETY: the interpreter runs on one thread; nothing reads the environment concurrently.
                            match value {
                                Some(Value::Str(v)) => unsafe { std::env::set_var(&key, &*String::from_utf8_lossy(v)) },
                                _ => unsafe { std::env::remove_var(&key) },
                            }
                            Ok(Some(Value::Null))
                        }
                        (Some(Value::Str(set)), ..) => {
                            self.gap(format!("world.SetConfig({}): only the env set is implemented", String::from_utf8_lossy(set)));
                            Err(format!("world.SetConfig of the {} set is not implemented", String::from_utf8_lossy(set)))
                        }
                        _ => Err("world.SetConfig needs a set, a name and a value".into()),
                    };
                }
                _ => {}
            }
        }
        if let Value::Obj(o) = receiver {
            if let Some(Kind::Savefile(id)) = self.objects.get(o.0 as usize).map(|x| &x.kind) {
                let id = *id;
                if name == b"ExportText" {
                    return self.savefile_export_text(id, args.first()).map(Some);
                }
                // `S.Flush()`: DreamDaemon writes the buffered savefile out; ours lives in memory (`fexists` reports an open
                // savefile's path), so there is nothing to write. Returns null (host corpus `savefile_flush_exists`).
                if name == b"Flush" {
                    self.gap("note: savefile.Flush() writes nothing (savefiles are in memory only)");
                    return Ok(Some(Value::Null));
                }
            }
        }
        // A built-in event proc of an atom that no DM type overrides on this branch (`thing.Uncrossed(src)` on an /obj that never
        // defines it): BYOND's own default runs, as for `..()` (host corpus `census_builtin_event_procs`).
        if matches!(name, b"Enter" | b"Exit" | b"Cross" | b"Uncross" | b"Entered" | b"Exited" | b"Crossed" | b"Uncrossed" | b"Bump")
            && self.is_obj_of(receiver, self.roots.atom)
        {
            return self.call_parent(receiver, name, args).map(Some);
        }
        self.gap(format!("call_proc: built-in proc `{}` on an object", String::from_utf8_lossy(name)));
        Ok(None)
    }

    fn call_parent_vm(&mut self, vm: &mut rustydream_bvm::Vm, src: &Value, name: &[u8], _args: &[Value]) -> Option<HostResult<Value>> {
        // The default `/client/New()` makes (or finds) the mob and runs its `Login()`, which needs the interpreter.
        let Value::Obj(c) = src else { return None };
        if name == b"New" && self.clients.by_obj(*c).is_some() {
            return Some(Ok(crate::client::default_client_new(vm, self, *c)));
        }
        // The default `/client/Topic()` calls `hsrc.Topic(href, href_list)` (`client.rs` `topic`).
        if name == b"Topic" && self.clients.by_obj(*c).is_some() {
            let usr = crate::client::var(self, *c, b"mob");
            return Some(crate::client::client_topic_default(vm, self, _args, usr).or_else(|e| {
                self.gap(format!("note: default client/Topic failed ({e})"));
                Ok(Value::Null)
            }));
        }
        // The default `/client` mouse procs forward to the atom's own (`/client/Click()`'s `..()` in the game, `entry.dm`).
        if matches!(name, b"Click" | b"DblClick" | b"MouseDown" | b"MouseUp" | b"MouseDrop" | b"MouseDrag" | b"MouseEntered" | b"MouseExited" | b"MouseMove" | b"MouseWheel")
            && self.clients.by_obj(*c).is_some()
        {
            let usr = crate::client::var(self, *c, b"mob");
            return Some(crate::client::client_mouse_default(vm, self, name, _args, usr).or_else(|e| {
                self.gap(format!("note: default client/{} failed ({e})", String::from_utf8_lossy(name)));
                Ok(Value::Null)
            }));
        }
        None
    }

    fn call_parent(&mut self, src: &Value, name: &[u8], args: &[Value]) -> HostResult<Value> {
        let Value::Obj(o) = src else { return Ok(Value::Null) };
        let o = *o;
        // The default `/mob/Login()` places a mob that has no location (`client.rs`).
        if name == b"Login" && self.is_type(o, self.roots.mob) {
            crate::client::default_login(self, o);
            return Ok(Value::Null);
        }
        match name {
            // `/atom/movable/New(loc)` places the new atom.
            b"New" => {
                // `/image/New(icon, loc, icon_state, layer, dir)` of an image subtype that overrides New and calls `..()`.
                if let Some(it) = self.roots.image.filter(|it| self.is_obj_of(src, Some(*it))) {
                    if !args.is_empty() {
                        self.image_init(o, it, args.to_vec(), Vec::new());
                    }
                    return Ok(Value::Null);
                }
                if self.is_obj_of(src, self.roots.movable) {
                    if let Some(Value::Obj(l)) = args.first() {
                        self.relocate(o, Some(*l));
                    }
                }
                Ok(Value::Null)
            }
            // The default `world/Error(exception)` prints the runtime error to the log, as DreamDaemon does.
            b"Error" => {
                let mut lines = Vec::new();
                if let Some(Value::Obj(e)) = args.first() {
                    let get = |w: &mut Self, n: &[u8]| {
                        let id = w.names.intern(n);
                        rustydream_bvm::Host::get_var(w, *e, Name { id, text: n }).unwrap_or(Value::Null)
                    };
                    let txt = |v: &Value| match v {
                        Value::Str(s) => String::from_utf8_lossy(s).into_owned(),
                        Value::Num(n) => rustydream_bvm::format_number(*n),
                        _ => String::new(),
                    };
                    let (n, f, l) = (get(self, b"name"), get(self, b"file"), get(self, b"line"));
                    lines.push(format!("runtime error: {}", txt(&n)));
                    if !txt(&f).is_empty() {
                        lines.push(format!("  source file: {},{}", txt(&f), txt(&l)));
                    }
                }
                for line in lines {
                    self.log_lines += 1;
                    if self.echo_log {
                        println!("world.log: [{:.2}s cpu={:.2}s t{}] {line}", crate::run::epoch().elapsed().as_secs_f64(), crate::run::thread_cpu_secs(), self.time);
                    }
                    if let Some(c) = self.log_capture.as_mut() {
                        c.push(line.clone());
                    }
                }
                self.gap("note: world.Error default handler logged a runtime error");
                Ok(Value::Null)
            }
            b"Del" | b"Destroy" => {
                self.delete_object(o)?;
                Ok(Value::Num(1.0))
            }
            b"Enter" | b"Exit" | b"Cross" | b"Uncross" => Ok(Value::Num(1.0)),
            b"Entered" | b"Exited" | b"Crossed" | b"Uncrossed" | b"Bump" | b"Click" | b"DblClick" | b"MouseDown"
            | b"MouseUp" | b"MouseDrop" | b"MouseEntered" | b"MouseExited" | b"MouseMove" | b"MouseWheel"
            | b"Stat" | b"Topic" => Ok(Value::Null),
            // mob/Logout()'s default does nothing (host corpus `logout_default`; mob_state_keys).
            b"Logout" => Ok(Value::Null),
            // world/IsBanned()'s default reads the host's ban file (`keyban`); the runtime keeps none, so nobody is banned
            // (`docs/net-threads.md` "Logout, reconnect, bans").
            b"IsBanned" => Ok(Value::Null),
            // The proc profiler is the interpreter's sampled stack profiler (bvm `stackprof.rs`), on when `BVM_PROFILE_STACKS`
            // names a directory: `PROFILE_START` (0) starts it, `PROFILE_STOP` (1) stops it, `PROFILE_CLEAR` (2) drops the samples,
            // and a call with a `format` writes the samples since the last write as one window of that directory (`stackdump.rs`,
            // tables by `runtime/tools/boot_profile.py`). The runner applies each after the slice. What the call returns is not built:
            // `format = "json"` reads back an empty JSON array, as DreamDaemon's sendmaps profile is with no clients (host corpus
            // `profile_sendmaps_json`; `time_track` copies it). The sendmaps profile has nothing to sample.
            b"Profile" => {
                let json = args.iter().any(|a| matches!(a, Value::Str(t) if &t[..] == b"json"));
                let sendmaps = args.iter().any(|a| matches!(a, Value::Str(t) if &t[..] == b"sendmaps"));
                if !sendmaps {
                    let command = args.first().and_then(Value::as_num).unwrap_or(0.0) as i64;
                    let format = args.get(2).is_some_and(|a| !matches!(a, Value::Null));
                    use crate::world::ProfileRequest as R;
                    match command {
                        1 => self.profile_requests.push(R::Stop),
                        2 => self.profile_requests.push(R::Clear),
                        _ => {
                            self.profile_requests.push(R::Start);
                            if format {
                                self.profile_requests.push(R::Dump);
                            }
                        }
                    }
                }
                self.gap("note: world.Profile() returns no data (the samples go to BVM_PROFILE_STACKS windows)");
                Ok(if json { Value::text("[]") } else { Value::Null })
            }
            b"Move" => {
                let to = match args.first() {
                    Some(Value::Obj(l)) => Some(*l),
                    _ => None,
                };
                self.move_default(o, to, args.get(1).and_then(Value::as_num))?;
                self.gap("note: Move() relocates without running Enter/Entered/Exited/Cross hooks");
                // A successful move answers the distance in pixels: 32 for a one-tile step on DreamDaemon 516 (world.icon_size 32;
                // host corpus `step_rand_moves_once`, where `. = ..()` in an override reads it). step() and friends answer 1.
                Ok(Value::Num(32.0))
            }
            other => {
                self.gap(format!("call_parent: built-in `{}` has no implementation", String::from_utf8_lossy(other)));
                Err(format!("built-in proc {} is not implemented", String::from_utf8_lossy(other)))
            }
        }
    }

    fn contents(&mut self, container: &Value) -> HostResult<Vec<Value>> {
        match container {
            Value::Obj(o) if matches!(self.obj(*o).kind, Kind::World) => Ok(self.world_atoms(0)),
            Value::Obj(o) => Ok(self.contents_items(*o)),
            Value::Type { ty, .. } => {
                let ty = *ty;
                Ok((2..self.objects.len())
                    .filter(|i| {
                        let ob = &self.objects[*i];
                        !ob.deleted && ob.ty.is_some_and(|t| self.types.is_a(t, ty))
                    })
                    .map(|i| Value::Obj(ObjId(i as u32)))
                    .collect())
            }
            other => Err(format!("iteration over a {} is not supported", other.kind_name())),
        }
    }

    fn contents_for_loop(&mut self, container: &Value, mask: u32) -> HostResult<Vec<Value>> {
        if mask == 0 {
            return self.contents(container);
        }
        match container {
            // `for(var/area/A in world)`: the objects of the loop's categories only (was every atom, then skipped one by one).
            Value::Obj(o) if matches!(self.obj(*o).kind, Kind::World) => Ok(self.world_atoms(mask)),
            // `for(var/turf/T in area)`: an area holds its turfs and what stands on them; only the turfs when the loop takes no movable.
            Value::Obj(o) if mask & (1 | 2) == 0 && self.is_type(*o, self.roots.area) => {
                if mask & 32 == 0 {
                    return Ok(Vec::new());
                }
                Ok(self.obj(*o).contents.iter().map(|t| Value::Obj(*t)).collect())
            }
            _ => self.contents(container),
        }
    }

    fn report_error(&mut self, message: &str) {
        self.gap(format!("runtime error: {message}"));
    }

    /// `catch(var/exception/e)` of a runtime error: an `/exception` object whose `name` is the message (the text when the program has no such type).
    fn runtime_exception(&mut self, message: &str) -> Value {
        let ty = self.image.types.iter().position(|t| self.image.string(t.path) == b"/exception").map(|i| TypeId(i as u32));
        let Some(ty) = ty else { return Value::text(message) };
        let id = self.create_object(ty);
        let name = self.names.builtin.name;
        if let Some(slot) = self.var_slot(ty, name) {
            self.set_slot(id, slot, Value::text(message));
        } else {
            self.set_extra(id, name, Value::text(message));
        }
        Value::Obj(id)
    }

    fn take_host_created(&mut self) -> Vec<ObjId> {
        std::mem::take(&mut self.host_created)
    }

    fn place_created(&mut self, obj: ObjId, loc: &Value) {
        if let Value::Obj(l) = loc
            && self.is_obj_of(&Value::Obj(obj), self.roots.movable)
            && self.objects.get(l.0 as usize).is_some_and(|o| !o.deleted && matches!(o.kind, Kind::Real))
        {
            self.relocate(obj, Some(*l));
        }
    }

    fn replace_turf(&mut self, ty: TypeId, at: &Value) -> Option<ObjId> {
        match at {
            Value::Obj(l) => World::replace_turf(self, ty, *l),
            _ => None,
        }
    }

    fn is_file(&self, v: &Value) -> bool {
        matches!(v, Value::Obj(o) if self.objects.get(o.0 as usize).is_some_and(|ob| matches!(ob.kind, Kind::File(_))))
    }

    /// `isicon()` (host corpus `fcopy_rsc_icon`, `isicon_kinds`): a resource named `.dmi`/`.png`/`.gif`/`.jpg`/`.bmp` (not a
    /// `file()` of one, not a text),
    /// an icon value, or an object whose `icon` var holds one (an `/icon` datum).
    // `S["key"]` as a value reads the entry, as `S["key"] >> v` does (RemoveBan compares `banlist["key"]`).
    fn index_object(&mut self, obj: &Value, key: &Value) -> Option<HostResult<Value>> {
        let Value::Obj(o) = obj else { return None };
        if !matches!(self.obj(*o).kind, Kind::Savefile(_)) {
            return None;
        }
        Some(self.savefile_index(obj, key).and_then(|node| self.savefile_read(&node)))
    }

    fn is_icon(&mut self, v: &Value) -> bool {
        let named = |p: &[u8]| {
            let p = p.to_ascii_lowercase();
            [&b".dmi"[..], b".png", b".gif", b".jpg", b".jpeg", b".bmp"].iter().any(|e| p.ends_with(e))
        };
        match v {
            // An unnamed run-time entry was made from an icon (`icon_resource`).
            Value::Res(r) if self.dyn_res_of(*r).is_some_and(|i| self.dyn_res[i].0.is_empty()) => true,
            Value::Res(_) => self.path_of(v).is_some_and(|p| named(&p)),
            Value::Obj(o) => match &self.obj(*o).kind {
                Kind::Icon(_) => true,
                Kind::File(_) => false,
                Kind::Real => {
                    let icon_ty = self.types.by_path("/icon");
                    icon_ty.is_some_and(|t| self.obj(*o).ty.is_some_and(|ty| self.types.is_a(ty, t)))
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn take_park(&mut self) -> Option<u64> {
        self.clients.park.take()
    }

    /// A prompt's answer once its reply came (or its client left); a prompt no longer open answers null.
    fn park_answer(&mut self, token: u64) -> Option<Value> {
        let id = u32::try_from(token).ok()?;
        match self.clients.prompts.get(&id) {
            Some(p) if p.answer.is_none() => None,
            Some(_) => self.clients.prompts.remove(&id).and_then(|p| p.answer),
            None => Some(Value::Null),
        }
    }

    #[inline]
    fn is_deleted(&self, obj: ObjId) -> bool {
        self.objects.get(obj.0 as usize).is_some_and(|o| o.deleted)
    }

    fn heap_generation(&mut self) -> Option<u64> {
        Some(self.obj_gen)
    }

    fn visit_object_values(&mut self, f: &mut dyn FnMut(ObjId, &Value)) {
        for (i, o) in self.objects.iter().enumerate() {
            if o.deleted {
                continue;
            }
            let id = ObjId(i as u32);
            o.for_each_slot_value(|v| f(id, v));
            for (_, v) in &o.extra {
                f(id, v);
            }
            if let Some(l) = o.loc {
                f(l, &Value::Obj(id));
            }
        }
    }

    fn builtin_vm(&mut self, vm: &mut rustydream_bvm::Vm, opcode: u32, args: &[Value], operands: &[Operand]) -> HostResult<Value> {
        let name = ops::lookup(opcode).map_or("?", |r| r.name);
        match name {
            "LoadExt" => match (args.first(), args.get(1)) {
                (Some(l), Some(f)) => Ok(self.ext_load(l, f)),
                _ => Err("load_ext needs a library and a function".into()),
            },
            "CallExt" => match args.split_first() {
                Some((h, rest)) => self.ext_call(vm, h, rest),
                None => Err("call_ext without a handle".into()),
            },
            "CallExtArgList" => match (args.first(), args.get(1)) {
                (Some(h), Some(Value::List(l))) => {
                    let items = self.lists.get(*l).map(|x| x.items.clone()).unwrap_or_default();
                    self.ext_call(vm, h, &items)
                }
                (Some(h), _) => self.ext_call(vm, h, &[]),
                (None, _) => Err("call_ext without a handle".into()),
            },
            "CallLib" => match args {
                [l, f, rest @ ..] => self.lib_call(vm, l, f, rest),
                _ => Err("call() needs a library and a function".into()),
            },
            "CallLibArgList" => match args {
                [l, f, Value::List(a)] => {
                    let items = self.lists.get(*a).map(|x| x.items.clone()).unwrap_or_default();
                    self.lib_call(vm, l, f, &items)
                }
                [l, f, ..] => self.lib_call(vm, l, f, &[]),
                _ => Err("call() needs a library and a function".into()),
            },
            // `locate(/area/x)` with no area of that type in the world makes one (no turfs, no location; its `New()` runs) and answers
            // it, as DreamDaemon does (host corpus `locate_area_type_makes_one`): a shuttle whose area no map places still finds it
            // (`/datum/shuttle/New`, the Space Bus on Southern Cross). Any other type, or an area that exists, is `builtin`'s.
            "LocateRef"
                if matches!(args.first(), Some(Value::Type { ty, .. }) if self.roots.area.is_some_and(|a| self.types.is_a(*ty, a))) =>
            {
                let found = self.builtin(opcode, args, operands)?;
                match (&found, args.first()) {
                    (Value::Null, Some(Value::Type { ty, .. })) => vm.new_sync(self, *ty, Vec::new()).map_err(|e| e.message),
                    _ => Ok(found),
                }
            }
            // `matrix(a, b, c, d, e, f)` is `new /matrix(...)`; the operation forms (a matrix and a MATRIX_ mode) are not implemented.
            "MatrixNew" if args.len() <= 6 && !matches!(args.first(), Some(Value::Obj(_))) => {
                let ty = self.types.by_path("/matrix").ok_or("matrix(): the program has no /matrix type")?;
                vm.new_sync(self, ty, args.to_vec()).map_err(|e| e.message)
            }
            // The operation forms: `matrix(m, ..., mode)` (`/matrix/proc/Scale` and the rest compile to these): matrix.rs.
            "MatrixNew" => self.matrix_op(args),
            // `step(A, dir)`, `step_to(A, trg, min)`, `step_towards(A, trg)`, `step_away(A, trg, max)`: one call of the mover's
            // `Move(turf, dir)`, its result the flag. `step_to` takes the direct step only (DreamDaemon also tries a way around an
            // obstacle; not built). Nothing moves when the mover is within `min` (`step_to`) or beyond `max` (`step_away`).
            // `step_rand(A)`: one `Move()` toward one of the eight directions, drawn from the world's generator (one draw). Which
            // direction DreamDaemon draws, and whether it retries a blocked one, is not matched: host corpus `step_rand_moves_once`
            // checks only that the mover ends on an adjacent turf and the flag.
            "Step" | "StepTo" | "StepTowards" | "StepAway" | "StepRand" => self.step_builtin(vm, name, args),
            // `view()`, `range(1)`, ... without a centre: the centre is the caller's `usr` (storage pickup closes the windows of
            // the mobs in `range(1)`: p2_storage/picking_up_a_storage_closes_it; host corpus `range_default_usr`).
            "View" | "OView" | "Viewers" | "OViewers" | "Hearers" | "OHearers" | "Range" | "ORange"
                if !args.iter().any(|a| matches!(a, Value::Obj(_))) && vm.host_usr.is_some() =>
            {
                let usr = vm.host_usr.map_or(Value::Null, Value::Obj);
                let full = [args.first().cloned().unwrap_or(Value::Null), usr];
                self.builtin(opcode, &full, operands)
            }
            // `turn(d, angle)` of anything but the eight directions by a non-zero angle: a random one of the eight (DreamDaemon answered
            // turn(0, 90) with 10 in one run and 8 in the next; host corpus `step_no_direction`; a table flip with the actor on the
            // table's turf recursed forever on turn(0, 90) == 0). The other forms are `builtin`'s.
            "Turn" if matches!(args.first(), Some(Value::Num(d)) if ![1, 2, 4, 8, 5, 6, 9, 10].contains(&(*d as i32)) || d.fract() != 0.0)
                && args.get(1).and_then(num).is_some_and(|a| (((a / 45.0).round() as i32) * 45).rem_euclid(360) != 0) =>
            {
                const DIRS: [i32; 8] = [NORTH, SOUTH, EAST, WEST, NORTH | EAST, NORTH | WEST, SOUTH | EAST, SOUTH | WEST];
                Ok(Value::Num(DIRS[((vm.rand_unit() * 8.0) as usize).min(7)] as f32))
            }
            // `get_step_away(ref, trg)` with ref at trg: a random neighbour (host corpus `get_step_family`); otherwise the
            // plain builtin.
            "GetStepAway" => {
                let at = match (args.first(), args.get(1)) {
                    (Some(Value::Obj(a)), Some(Value::Obj(t))) => self.coords(*a).zip(self.coords(*t)).filter(|(p, q)| p == q).map(|(p, _)| p),
                    _ => None,
                };
                let Some(p) = at else { return self.builtin(opcode, args, operands) };
                const STEPS: [(i32, i32); 8] = [(0, 1), (0, -1), (1, 0), (-1, 0), (1, 1), (-1, 1), (1, -1), (-1, -1)];
                let (sx, sy) = STEPS[((vm.rand_unit() * 8.0) as usize).min(7)];
                Ok(self.turf_at(i32::from(p[0]) + sx, i32::from(p[1]) + sy, i32::from(p[2])).map_or(Value::Null, Value::Obj))
            }
            _ => self.builtin(opcode, args, operands),
        }
    }

    fn builtin(&mut self, opcode: u32, args: &[Value], _operands: &[Operand]) -> HostResult<Value> {
        let name = ops::lookup(opcode).map_or("?", |r| r.name);
        let flag = |b: bool| Ok(Value::bool(b));
        let a0 = args.first();
        match name {
            "IsLoc" => flag(a0.is_some_and(|v| {
                self.is_obj_of(v, self.roots.turf)
                    || self.is_obj_of(v, self.roots.area)
                    || self.is_obj_of(v, self.roots.obj)
                    || self.is_obj_of(v, self.roots.mob)
            })),
            "IsMob" => flag(a0.is_some_and(|v| self.is_obj_of(v, self.roots.mob))),
            "IsObj" => flag(a0.is_some_and(|v| self.is_obj_of(v, self.roots.obj))),
            "IsArea" => flag(a0.is_some_and(|v| self.is_obj_of(v, self.roots.area))),
            "IsTurf" => flag(a0.is_some_and(|v| self.is_obj_of(v, self.roots.turf))),
            "IsMovable" => flag(a0.is_some_and(|v| self.is_obj_of(v, self.roots.movable))),
            "LocatePos" => {
                let n = |i: usize| args.get(i).and_then(num).unwrap_or(0.0) as i32;
                Ok(self.turf_at(n(0), n(1), n(2)).map_or(Value::Null, Value::Obj))
            }
            "GetStep" => {
                let (Some(Value::Obj(o)), Some(d)) = (a0, args.get(1).and_then(num)) else { return Ok(Value::Null) };
                let Some(c) = self.coords(*o) else { return Ok(Value::Null) };
                let d = d as i32;
                let (dx, dy) = dir_delta(d);
                let dz = if d & 16 != 0 { 1 } else if d & 32 != 0 { -1 } else { 0 };
                Ok(self
                    .turf_at(i32::from(c[0]) + dx, i32::from(c[1]) + dy, i32::from(c[2]) + dz)
                    .map_or(Value::Null, Value::Obj))
            }
            // `get_step_towards(ref, trg)`, `get_step_to(ref, trg, min)`, `get_step_away(ref, trg, max)`: the turf one step from ref
            // toward (away from) trg; null when ref is within `min` of trg (`get_step_to`) or beyond `max` (`get_step_away`, default
            // 5), or on another level. The direct step only: DreamDaemon's way around a dense obstacle is not built (host corpus
            // `get_step_family`, `get_step_walls`).
            "GetStepTowards" | "GetStepTo" | "GetStepAway" => {
                let (Some(Value::Obj(a)), Some(Value::Obj(t))) = (a0, args.get(1)) else { return Ok(Value::Null) };
                let (Some(p), Some(q)) = (self.coords(*a), self.coords(*t)) else { return Ok(Value::Null) };
                if p[2] != q[2] {
                    return Ok(Value::Null);
                }
                let (dx, dy) = (i32::from(q[0]) - i32::from(p[0]), i32::from(q[1]) - i32::from(p[1]));
                let dist = dx.abs().max(dy.abs());
                let limit =
                    args.get(2).filter(|v| !matches!(v, Value::Null)).and_then(num).unwrap_or(if name == "GetStepAway" { 5.0 } else { 0.0 })
                        as i32;
                if (name == "GetStepTo" && dist <= limit) || (name == "GetStepAway" && dist > limit) {
                    return Ok(Value::Null);
                }
                // At trg itself DreamDaemon gives ref's own turf (`get_step_towards`) and a random neighbour (`get_step_away`: 3,3 and
                // 2,1 on two runs).
                let (sx, sy) = match (name, dx == 0 && dy == 0) {
                    // (Handled in builtin_vm, which has the random generator.)
                    ("GetStepAway", true) => return Err("get_step_away at its target reached the plain builtin".into()),
                    ("GetStepAway", false) => (-dx.signum(), -dy.signum()),
                    _ => (dx.signum(), dy.signum()),
                };
                Ok(self.turf_at(i32::from(p[0]) + sx, i32::from(p[1]) + sy, i32::from(p[2])).map_or(Value::Null, Value::Obj))
            }
            "GetDist" => {
                let (Some(Value::Obj(a)), Some(Value::Obj(b))) = (a0, args.get(1)) else { return Ok(Value::Num(127.0)) };
                match (self.coords(*a), self.coords(*b)) {
                    (Some(p), Some(q)) if p[2] == q[2] => {
                        let dx = (i32::from(p[0]) - i32::from(q[0])).abs();
                        let dy = (i32::from(p[1]) - i32::from(q[1])).abs();
                        Ok(Value::Num(dx.max(dy) as f32))
                    }
                    _ => Ok(Value::Num(127.0)),
                }
            }
            "GetDir" => {
                let (Some(Value::Obj(a)), Some(Value::Obj(b))) = (a0, args.get(1)) else { return Ok(Value::Num(0.0)) };
                let (Some(p), Some(q)) = (self.coords(*a), self.coords(*b)) else { return Ok(Value::Num(0.0)) };
                let dx = i32::from(q[0]) - i32::from(p[0]);
                let dy = i32::from(q[1]) - i32::from(p[1]);
                let mut d = 0;
                if dy > 0 {
                    d |= NORTH
                } else if dy < 0 {
                    d |= SOUTH
                }
                if dx > 0 {
                    d |= EAST
                } else if dx < 0 {
                    d |= WEST
                }
                Ok(Value::Num(d as f32))
            }
            "Turn" => {
                // `turn(matrix, angle)`: a new matrix, the old one turned (animate_shake; host corpus `turn_matrix`).
                if let (Some(v @ Value::Obj(m)), Some(a)) = (a0, args.get(1).and_then(num)) {
                    if self.is_matrix(v) {
                        let t = self.matrix_read(*m)?;
                        return self.matrix_new(crate::matrix::rotate(t, a));
                    }
                }
                if let (Some(v @ Value::Obj(_)), Some(a)) = (a0, args.get(1).and_then(num)) {
                    let v = v.clone();
                    return self.icon_turn(&v, a);
                }
                // `turn('file.dmi', angle)`: the file read as an icon, turned; a new icon resource (host corpus `turn_icon_file`).
                if let (Some(v @ Value::Res(_)), Some(a)) = (a0, args.get(1).and_then(num)) {
                    let icon = self.icon_new(std::slice::from_ref(v))?;
                    return self.icon_turn(&icon, a);
                }
                let (Some(Value::Num(d)), Some(a)) = (a0, args.get(1).and_then(num)) else {
                    return Err("turn() of this value is not implemented".into());
                };
                // Clockwise degrees per direction.
                let deg = |d: i32| match d {
                    1 => Some(0),
                    5 => Some(45),
                    4 => Some(90),
                    6 => Some(135),
                    2 => Some(180),
                    10 => Some(225),
                    8 => Some(270),
                    9 => Some(315),
                    _ => None,
                };
                let step = ((a / 45.0).round() as i32) * 45;
                // Anything but the eight directions comes back as it is when turned by no angle; turned by an angle it is a random
                // one of the eight, drawn in `builtin_vm` (host corpus `step_no_direction`).
                let Some(start) = deg(*d as i32) else { return Ok(Value::Num(*d)) };
                // A positive angle turns anticlockwise (turn(NORTH, 90) is WEST; host corpus `step_no_direction`).
                let end = (start - step).rem_euclid(360);
                let out = [(0, 1), (45, 5), (90, 4), (135, 6), (180, 2), (225, 10), (270, 8), (315, 9)];
                Ok(Value::Num(out.iter().find(|e| e.0 == end).map_or(0.0, |e| e.1 as f32)))
            }
            "TypesOf" => {
                let mut roots = Vec::new();
                let mut proc_paths = Vec::new();
                for v in args {
                    match v {
                        Value::Type { ty, .. } => roots.push(*ty),
                        Value::Str(s) => {
                            let path = String::from_utf8_lossy(s).into_owned();
                            if let Some(t) = self.types.by_path(&path) {
                                roots.push(t);
                            } else if let Some(owner) = path.strip_suffix("/proc").or_else(|| path.strip_suffix("/verb")) {
                                // `typesof(/T/proc)`: the procs `T` itself lists, as paths.
                                if let Some(t) = self.types.by_path(owner) {
                                    for (name, _) in self.types.info(t).procs.iter() {
                                        let n: Vec<u8> = self.image.strings[name.0 as usize].iter().map(|b| if *b == b' ' { b'_' } else { *b }).collect();
                                        let mut full = path.clone().into_bytes();
                                        full.push(b'/');
                                        full.extend_from_slice(&n);
                                        proc_paths.push(Value::bytes(&full));
                                    }
                                } else {
                                    self.gap(format!("typesof({path}): no such type"));
                                }
                            }
                        }
                        other => self.gap(format!("typesof: argument of kind {} ({other:?})", other.kind_name())),
                    }
                }
                let mut out = proc_paths;
                // The matching types, found once per root set (the game asks for the same few roots thousands of times).
                // Each root's subtree is walked through the child lists (built once), not by testing every type against every
                // root: the static-entry build asks for one distinct root per declaring block (6934 of them).
                if !self.typesof_cache.contains_key(&roots) {
                    if self.type_children.is_empty() {
                        let mut children = vec![Vec::new(); self.types.types.len()];
                        for (i, t) in self.types.types.iter().enumerate() {
                            if let Some(p) = t.parent {
                                children[p.index()].push(TypeId(i as u32));
                            }
                        }
                        self.type_children = children;
                    }
                    // DreamDaemon lists each root's subtree parent first, siblings in declaration order (host corpus
                    // `typesof_label_order`); the image numbers a parent after its children, so its order is not that one.
                    let mut hit = vec![false; self.type_children.len()];
                    let mut found_ids: Vec<TypeId> = Vec::new();
                    for r in &roots {
                        if r.index() >= self.type_children.len() {
                            continue;
                        }
                        let mut stack = vec![*r];
                        while let Some(t) = stack.pop() {
                            if std::mem::replace(&mut hit[t.index()], true) {
                                continue;
                            }
                            found_ids.push(t);
                            let mut kids = self.type_children[t.index()].clone();
                            kids.sort_unstable();
                            stack.extend(kids.into_iter().rev());
                        }
                    }
                    let found: Vec<Value> = found_ids.into_iter().map(|t| self.type_value(t)).collect();
                    self.typesof_cache.insert(roots.clone(), found);
                }
                out.extend(self.typesof_cache[&roots].iter().cloned());
                Ok(Value::List(self.lists.alloc_items(out)))
            }
            "Text2Path" => match a0 {
                Some(Value::Str(s)) => {
                    let path = String::from_utf8_lossy(s).into_owned();
                    if let Some(t) = self.types.by_path(&path) {
                        return Ok(self.type_value(t));
                    }
                    // `/T/proc/name` and `/T/verb/name`: the proc `T` itself declares.
                    for marker in ["/proc/", "/verb/"] {
                        if let Some(at) = path.rfind(marker) {
                            let (owner, name) = (&path[..at], &path[at + marker.len()..]);
                            if let Some(t) = self.types.by_path(if owner.is_empty() { "/" } else { owner }) {
                                return Ok(self.own_proc_value(t, name).unwrap_or(Value::Null));
                            }
                        }
                    }
                    Ok(Value::Null)
                }
                _ => Ok(Value::Null),
            },
            "LocateRef" => match a0 {
                Some(Value::Type { ty, .. }) => {
                    let ty = *ty;
                    Ok((2..self.objects.len())
                        .find(|i| {
                            let o = &self.objects[*i];
                            !o.deleted && o.ty.is_some_and(|t| self.types.is_a(t, ty))
                        })
                        .map_or(Value::Null, |i| Value::Obj(ObjId(i as u32))))
                }
                Some(Value::Str(s)) => Ok(self.locate_ref_text(&s.clone())),
                Some(Value::Obj(o)) => Ok(Value::Obj(*o)),
                _ => Ok(Value::Null),
            },
            "LocateType" => {
                let items: Vec<Value> = match args.get(1) {
                    Some(Value::List(l)) => self.lists.get(*l).map(|l| l.items.clone()).unwrap_or_default(),
                    Some(c @ Value::Obj(_)) => self.contents(c)?,
                    _ => Vec::new(),
                };
                match a0 {
                    Some(Value::Type { ty, .. }) => {
                        let ty = *ty;
                        Ok(items
                            .into_iter()
                            .find(|v| matches!(v, Value::Obj(o) if self.obj(*o).ty.is_some_and(|t| self.types.is_a(t, ty))))
                            .unwrap_or(Value::Null))
                    }
                    Some(Value::Obj(want)) => {
                        Ok(items.into_iter().find(|v| matches!(v, Value::Obj(o) if o == want)).unwrap_or(Value::Null))
                    }
                    _ => Err("locate(tag) in a container is not implemented".into()),
                }
            }
            "Ref" => match a0 {
                Some(Value::Obj(o)) => Ok(Value::text(&format!("[0x{:x}]", 0x200_0000u32 | o.0))),
                Some(Value::List(l)) => Ok(Value::text(&format!("[0x{:x}]", 0x5000_0000u32 | l.0))),
                // A compiled resource has a reference like an object's (`[0x...]`; host corpus `census_ref_resource`). The tag byte
                // is 0x0c here; DreamDaemon's id is its resource table index, which no caller reads back.
                Some(Value::Res(r)) => Ok(Value::text(&format!("[0x{:x}]", 0x0c00_0000u32 | r.0))),
                // `ref(null)` is "[0x0]", as `\ref[null]` (host corpus `vars_ref_null`).
                Some(Value::Null) | None => Ok(Value::text("[0x0]")),
                // A text's reference names its string-table entry: tag 0x06, the same for equal texts (host corpus `ref_text`).
                Some(Value::Str(t)) => {
                    let id = self.names.intern(t);
                    Ok(Value::text(&format!("[0x{:x}]", 0x0600_0000u32 | (id.0 & 0x00ff_ffff))))
                }
                // A number's reference is its float bits with 0x2a or'd into the top byte (host corpus `text2num_of_number`:
                // ref(5) "[0x6aa00000]", ref(0) "[0x2a000000]", ref(1) "[0x3f800000]").
                Some(Value::Num(n)) => Ok(Value::text(&format!("[0x{:x}]", n.to_bits() | 0x2a00_0000))),
                Some(other) => Err(format!("ref() of a {} is not implemented", other.kind_name())),
            },
            // The sight built-ins and range()/orange(): one kernel and list order (sight.rs, sight corpus).
            "View" | "OView" | "Viewers" | "OViewers" | "Hearers" | "OHearers" | "Range" | "ORange" => {
                use crate::sight::SightKind as K;
                let kind = match name {
                    "View" => K::View,
                    "OView" => K::OView,
                    "Viewers" => K::Viewers,
                    "OViewers" => K::OViewers,
                    "Hearers" => K::Hearers,
                    "OHearers" => K::OHearers,
                    "Range" => K::Range,
                    _ => K::ORange,
                };
                let items = self.sight_list(kind, args);
                Ok(Value::List(self.lists.alloc_items(items)))
            }
            "Block" | "BlockCoordinates" => {
                // `block(x1, y1, z1, x2, y2, z2)` (the six-number form, clamped to the map; a missing x2/y2/z2 is x1/y1/z1: host
                // corpus `block_coordinates_defaults`) or `block(A, B)` of two turfs.
                let corners = if args.len() == 6 {
                    let c: Vec<i32> = (0..6)
                        .map(|i| match &args[i] {
                            Value::Null if i >= 3 => args[i - 3].as_num().unwrap_or(0.0) as i32,
                            v => v.as_num().unwrap_or(0.0) as i32,
                        })
                        .collect();
                    let [dx, dy, dz] = self.dims.map(i32::from);
                    let cl = |v: i32, hi: i32| v.clamp(1, hi.max(1)) as u16;
                    Some(([cl(c[0], dx), cl(c[1], dy), cl(c[2], dz)], [cl(c[3], dx), cl(c[4], dy), cl(c[5], dz)]))
                } else if let (Some(Value::Obj(a)), Some(Value::Obj(b))) = (a0, args.get(1)) {
                    self.coords(*a).zip(self.coords(*b))
                } else {
                    None
                };
                let Some((p, q)) = corners else { return Ok(self.empty_list()) };
                let mut out = Vec::new();
                for z in p[2].min(q[2])..=p[2].max(q[2]) {
                    for y in p[1].min(q[1])..=p[1].max(q[1]) {
                        for x in p[0].min(q[0])..=p[0].max(q[0]) {
                            if let Some(t) = self.turf_at(i32::from(x), i32::from(y), i32::from(z)) {
                                out.push(Value::Obj(t));
                            }
                        }
                    }
                }
                Ok(Value::List(self.lists.alloc_items(out)))
            }
            "NewImage" | "NewImageArgs" | "NewImageArgList" => self.make_image(name, args),
            // The built-in `/database` and `/database/query` (database.rs).
            "Database" => self.database_op(args),
            "Index" => match (a0, args.get(1)) {
                (Some(sf), Some(k)) => self.savefile_index(sf, k),
                _ => Err("savefile index needs a savefile and a key".into()),
            },
            "Read" => match a0 {
                Some(n) => self.savefile_read(n),
                None => Err("savefile read without a node".into()),
            },
            // `generator(type, A, B, rand)`: /generator/New stores this value on the generator (its Rand() reads it). Held as
            // `list(type, rand, A, B)`; drawing from it (`Rand` of that value) is not implemented. Particle types set generators
            // as var defaults, so making one is what the game reaches.
            "GeneratorInitialize" => Ok(Value::List(self.lists.alloc_items(args.to_vec()))),
            "IconNew" => self.icon_new(args),
            // The walks: each repeats one step builtin on the world clock (`set_walk`, `step_walks`; host corpus `walk_family`).
            "Walk" | "WalkSpeed" => self.set_walk(&args.first().cloned().unwrap_or(Value::Null), "Step", args.get(1).cloned().unwrap_or(Value::Null), None, args.get(2)),
            "WalkRand" | "WalkRandSpeed" => self.set_walk(&args.first().cloned().unwrap_or(Value::Null), "StepRand", Value::Null, None, args.get(1)),
            "WalkTo" | "WalkToSpeed" => {
                let min = args.get(2).cloned().unwrap_or(Value::Num(0.0));
                self.set_walk(&args.first().cloned().unwrap_or(Value::Null), "StepTo", args.get(1).cloned().unwrap_or(Value::Null), Some(min), args.get(3))
            }
            "WalkAway" | "WalkAwaySpeed" => {
                let max = args.get(2).cloned().filter(|v| !v.is_null()).unwrap_or(Value::Num(5.0));
                self.set_walk(&args.first().cloned().unwrap_or(Value::Null), "StepAway", args.get(1).cloned().unwrap_or(Value::Null), Some(max), args.get(3))
            }
            "WalkTowards" | "WalkTowardsSpeed" => self.set_walk(&args.first().cloned().unwrap_or(Value::Null), "StepTowards", args.get(1).cloned().unwrap_or(Value::Null), None, args.get(2)),
            "IconBlend" => self.icon_blend(args),
            "IconInsert" => self.icon_insert(args),
            "IconGetPixel" => self.icon_get_pixel(args),
            "IconSwapColor" => self.icon_swap_color(args),
            "IconCrop" => self.icon_crop(args),
            "IconIntensity" => self.icon_set_intensity(args),
            "IconDrawBox" => self.icon_draw_box(args),
            "IconScale" => self.icon_scale(args),
            "IconMapColors" => self.icon_map_colors(args),
            "IconStates" => match a0 {
                Some(i) => self.icon_states(i, 0),
                None => Err("icon_states needs an icon".into()),
            },
            "IconStatesMode" => match (a0, args.get(1)) {
                (Some(i), m) => self.icon_states(i, m.and_then(num).unwrap_or(0.0) as i32),
                _ => Err("icon_states needs an icon".into()),
            },
            "IconSize" => match (a0, args.get(1).and_then(num)) {
                (Some(i), Some(w)) => self.icon_size(i, w as i32),
                _ => Err("icon size needs an icon and 1 or 2".into()),
            },
            "FilterNewArgList" => match a0 {
                Some(l) => self.filter_new(l),
                None => Err("filter() without arguments".into()),
            },
            // With no client connected a window command has no one to reach: DreamDaemon runs it and nothing happens. `browse()` and
            // `browse_rsc()` to a receiver without a client (world, a datum, a mob nobody plays) are the same: host corpus `op_browse_*`.
            // To a client (or a mob a client plays) they go on that connection's queue (`client.rs`); the I/O task encodes them.
            "WinOutput" | "WinSet" | "Browse" | "BrowseOpt" => {
                let target = match a0 {
                    Some(Value::Obj(o)) => self.client_conn_of(*o),
                    _ => None,
                };
                let Some(i) = target else {
                    self.gap(format!("note: {name} dropped (no client plays the receiver)"));
                    return Ok(Value::Null);
                };
                let text = |w: &mut Self, v: Option<&Value>| w.client_bytes(v);
                let command = match name {
                    // Output to a control is a line, like `<<` text: the newline is on the wire (headless `ui-output` capture).
                    // `output(file, control)` sends the file, not its path: DreamDaemon's `0x009f` metadata with
                    // `##action=output_file;window=<control>` (`docs/net-threads.md` "Browser windows").
                    "WinOutput" if matches!(args.get(1), Some(Value::Res(_)))
                        || matches!(args.get(1), Some(Value::Obj(o)) if matches!(self.obj(*o).kind, Kind::File(_))) =>
                    {
                        let path = self.path_of(&args[1]).map(|p| String::from_utf8_lossy(&p).replace('\\', "/")).unwrap_or_default();
                        RuntimeServerCommand::OutputFile { logical_path: path, control: String::from_utf8_lossy(&text(self, args.get(2))).into_owned() }
                    }
                    "WinOutput" => RuntimeServerCommand::TargetedOutput { text: [text(self, args.get(1)), b"\n".to_vec()].concat(), control: text(self, args.get(2)) },
                    "WinSet" => RuntimeServerCommand::Winset { control: text(self, args.get(1)), parameters: text(self, args.get(2)) },
                    _ => {
                        // `browse(null, options)` closes the window: operation 1 with no body (engine bridge, `ui-packets`).
                        let close = matches!(args.get(1), None | Some(Value::Null));
                        RuntimeServerCommand::Browse {
                            html: if close { Vec::new() } else { text(self, args.get(1)) },
                            options: if name == "BrowseOpt" { text(self, args.get(2)) } else { Vec::new() },
                            operation: u8::from(close),
                        }
                    }
                };
                if self.net.as_ref().is_some_and(|n| n.trace) {
                    eprintln!("[net] {name} to client {i}");
                }
                self.send_client(i, command);
                Ok(Value::Null)
            }
            // `receiver << browse_rsc(file, filename)`: the file goes into the client's cache under `filename` (default: the file's
            // own name). The connection task registers it (an archive resource keeps its registration; another file is loaded
            // and advertised late, `lib.rs` `BrowseResource`).
            // `alert()` and `input()` to a client: the prompt goes out and the fiber parks until the reply (`client.rs`).
            "Alert" => Ok(self.prompt_alert(args)),
            "WinGet" => Ok(self.winget(args, false)),
            "WinExists" => Ok(self.winget(args, true)),
            "Input" => {
                if self.net.as_ref().is_some_and(|n| n.trace) {
                    eprintln!("[net] Input args {args:?} operands {_operands:?}");
                }
                let word = |k: usize| match _operands.get(k) {
                    Some(Operand::Word(w)) => *w,
                    _ => 0,
                };
                Ok(self.prompt_input(args, word(0), word(2) & 0x40 != 0))
            }
            "PromptCheck" => Ok(a0.cloned().unwrap_or(Value::Null)),
            "BrowseRsc" => {
                let target = match a0 {
                    Some(Value::Obj(o)) => self.client_conn_of(*o),
                    _ => None,
                };
                let Some(i) = target else {
                    self.gap("note: BrowseRsc dropped (no client plays the receiver)");
                    return Ok(Value::Null);
                };
                let file = args.get(1).cloned().unwrap_or(Value::Null);
                let Some(path) = self.path_of(&file).map(|p| String::from_utf8_lossy(&p).replace('\\', "/")) else {
                    self.gap("note: BrowseRsc of a value that is not a file (dropped)");
                    return Ok(Value::Null);
                };
                let filename = match args.get(2) {
                    Some(Value::Str(t)) if !t.is_empty() => String::from_utf8_lossy(t).into_owned(),
                    _ => path.rsplit('/').next().unwrap_or(&path).to_string(),
                };
                if self.net.as_ref().is_some_and(|n| n.trace) {
                    eprintln!("[net] BrowseRsc {path} as {filename} to client {i}");
                }
                self.send_client(i, RuntimeServerCommand::BrowseResource { logical_path: path, filename });
                Ok(Value::Null)
            }
            "Time2Text" | "Time2TextTZ" => {
                let tz_shift = match args.get(2) {
                    Some(v) => num(v).map_or(0.0, |h| f64::from(h) * 36000.0),
                    None => 0.0,
                };
                let ts = a0.and_then(num).map_or_else(|| self.realtime_now(), f64::from);
                let fmt = match args.get(1) {
                    Some(Value::Str(f)) => String::from_utf8_lossy(f).into_owned(),
                    _ => "DDD MMM DD hh:mm:ss YYYY".to_string(),
                };
                Ok(Value::text(&time2text(ts + tz_shift, &fmt)))
            }
            "Flick" => {
                self.gap(format!("note: {name} is visual only and does nothing without clients"));
                Ok(Value::Null)
            }
            // `animate(A, var = v, ..., time = t)` sets A's vars to the end state at once (clients interpolate) and is null; host corpus
            // `census_animate_value`.
            "Animate" => {
                self.animate(args)?;
                Ok(Value::Null)
            }
            // `animate(A)` stops A's animation: its vars already hold the end state.
            "NullAnimate" => Ok(Value::Null),
            // `fcopy_rsc(x)`: a compiled resource is already in the cache (`sound()` passes its file through it); a path names the compiled
            // resource of that name; a file outside the .rsc becomes a new cache entry holding its bytes (host corpus `census_fcopy_rsc`,
            // `fcopy_rsc_file`).
            "FCopyRsc" => match a0 {
                None | Some(Value::Null) => Ok(Value::Null),
                Some(Value::Res(r)) => Ok(Value::Res(*r)),
                // An icon (or an /icon datum) becomes a cache entry holding it as a DMI (`human_dirs_mask` copies it to a path).
                Some(v @ Value::Obj(o)) if !matches!(self.obj(*o).kind, Kind::File(_)) => {
                    let v = v.clone();
                    Ok(Value::Res(self.icon_resource(&v)?))
                }
                Some(v) => {
                    let path = self.path_of(v).ok_or("fcopy_rsc(): the argument is not a file or a path")?;
                    let found = self.image.resources.iter().position(|d| d.path.is_some_and(|p| self.image.string(p) == &path[..]));
                    // The file on disk is what is copied: the compiled entry of that name only when it holds the same bytes
                    // (test `interim_icon_picker_actor` compares md5(fcopy_rsc(path)) with md5(file(path))).
                    let disk = std::fs::read(String::from_utf8_lossy(&path).as_ref()).ok();
                    match found {
                        Some(i) => {
                            let res = Value::Res(rustydream_image::ResId(i as u32));
                            match disk {
                                Some(bytes) if self.resource_bytes(&res).is_ok_and(|b| b != bytes) => {
                                    self.gap(format!("fcopy_rsc(\"{}\"): the file on disk differs from the compiled resource; the disk copy is used", String::from_utf8_lossy(&path)));
                                    self.add_dyn_res(&path).map(Value::Res)
                                }
                                _ => Ok(res),
                            }
                        }
                        None => self.add_dyn_res(&path).map(Value::Res),
                    }
                }
            },
            // `fcopy(src, dst)`: a resource's bytes or a file, written to the path; 1 on success, 0 on failure (host corpus `census_fcopy_rsc`).
            "FCopy" => {
                let Some(dst) = args.get(1).and_then(|v| self.path_of(v)) else { return Err("fcopy(): the destination is not a path".into()) };
                let dst = String::from_utf8_lossy(&dst).into_owned();
                let bytes = match a0 {
                    Some(v) => self.resource_bytes(v),
                    None => Err("fcopy(): no source".into()),
                };
                let ok = bytes.is_ok_and(|b| {
                    if let Some(dir) = std::path::Path::new(&dst).parent().filter(|d| !d.as_os_str().is_empty()) {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    std::fs::write(&dst, b).is_ok()
                });
                Ok(Value::bool(ok))
            }
            // `flist("dir/prefix")`: the files and subdirectories (with a trailing "/") of dir whose names start with prefix, sorted
            // (host corpus `census_flist`).
            "FList" => {
                let path = a0.and_then(|v| self.path_of(v)).map(|p| String::from_utf8_lossy(&p).into_owned()).unwrap_or_default();
                let (dir, prefix) = match path.rfind('/') {
                    Some(i) => (&path[..=i], &path[i + 1..]),
                    None => ("", &path[..]),
                };
                let mut names: Vec<String> = Vec::new();
                if let Ok(rd) = std::fs::read_dir(if dir.is_empty() { "." } else { dir }) {
                    for e in rd.flatten() {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if !name.starts_with(prefix) {
                            continue;
                        }
                        let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                        names.push(if is_dir { format!("{name}/") } else { name });
                    }
                }
                names.sort();
                let items = names.iter().map(|n| Value::text(n)).collect();
                Ok(Value::List(self.lists.alloc_items(items)))
            }
            "FExists" => match a0.and_then(|v| self.path_of(v)) {
                // A savefile this world opened exists as a file on DreamDaemon from its `new` on; ours is in memory
                // (host corpus `savefile_flush_exists`).
                Some(p) => Ok(Value::bool(
                    std::path::Path::new(&*String::from_utf8_lossy(&p)).exists() || self.savefile_open_at(&p),
                )),
                _ => Ok(Value::Num(0.0)),
            },
            "File2Text" => match a0.and_then(|v| self.path_of(v)) {
                Some(p) => match std::fs::read(&*String::from_utf8_lossy(&p)) {
                    Ok(b) => Ok(Value::Str(Arc::from(text_file_read(b).as_slice()))),
                    Err(_) => Ok(Value::Null),
                },
                _ => Ok(Value::Null),
            },
            "Text2File" => match (args.first(), args.get(1).and_then(|v| self.path_of(v))) {
                (Some(t), Some(p)) => {
                    use std::io::Write;
                    let mut text = match t {
                        Value::Str(s) => s.to_vec(),
                        Value::Num(n) => rustydream_bvm::format_number(*n).into_bytes(),
                        _ => Vec::new(),
                    };
                    // Each call ends its text with a newline (host corpus `text2file_newline`: "ab" then "cd" read back "ab\ncd\n").
                    text.push(b'\n');
                    let text = text_file_write(&text);
                    let path = String::from_utf8_lossy(&p).into_owned();
                    // Append handles stay open (opening a file per call cost about 4 ms on Windows: 13,560 error-log lines took 56 s).
                    // Writes go straight to the OS (no buffer), so a later file2text() of the same path sees them.
                    if !self.append_files.contains_key(&path) {
                        // text2file() makes the directories a path names (host corpus `census_flist`).
                        if let Some(dir) = std::path::Path::new(&path).parent().filter(|d| !d.as_os_str().is_empty()) {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                            Ok(f) => {
                                self.append_files.insert(path.clone(), f);
                            }
                            Err(_) => return Ok(Value::bool(false)),
                        }
                    }
                    let ok = self.append_files.get_mut(&path).is_some_and(|f| f.write_all(&text).is_ok());
                    Ok(Value::bool(ok))
                }
                _ => Err("text2file: the target is not a file path".into()),
            },
            "FDel" => match a0.and_then(|v| self.path_of(v)) {
                Some(p) => {
                    let path = String::from_utf8_lossy(&p).into_owned();
                    // A held append handle would keep the file from being deleted on Windows.
                    self.append_files.retain(|k, _| !k.starts_with(path.as_str()));
                    // `fdel("dir/")` deletes the directory and everything under it.
                    // An in-memory savefile at the path (or under the directory) goes too: a later `new /savefile(path)` starts empty.
                    let in_memory = self.savefile_forget(&p);
                    if path.ends_with('/') {
                        return Ok(Value::bool(std::fs::remove_dir_all(&path).is_ok() || in_memory));
                    }
                    Ok(Value::bool(std::fs::remove_file(&path).is_ok() || in_memory))
                }
                _ => Ok(Value::Num(0.0)),
            },
            _ => {
                self.gap(format!("built-in opcode {opcode:#x} {name}"));
                Err(format!("host: built-in {name} ({opcode:#x}) is not implemented"))
            }
        }
    }
}

impl World {
    /// `step()` and its family, one call (`builtin_vm`; a walk repeats one: `step_walks`).
    pub(crate) fn step_builtin(&mut self, vm: &mut rustydream_bvm::Vm, name: &str, args: &[Value]) -> HostResult<Value> {
            let Some(Value::Obj(m)) = args.first() else { return Ok(Value::Num(0.0)) };
            let m = *m;
            let Some(p) = self.coords(m) else { return Ok(Value::Num(0.0)) };
            let dir = if name == "StepRand" {
                const DIRS: [i32; 8] = [NORTH, SOUTH, EAST, WEST, NORTH | EAST, NORTH | WEST, SOUTH | EAST, SOUTH | WEST];
                DIRS[((vm.rand_unit() * 8.0) as usize).min(7)]
            } else if name == "Step" {
                args.get(1).and_then(num).unwrap_or(0.0) as i32
            } else {
                let Some(Value::Obj(t)) = args.get(1) else { return Ok(Value::Num(0.0)) };
                let Some(q) = self.coords(*t) else { return Ok(Value::Num(0.0)) };
                if p[2] != q[2] {
                    return Ok(Value::Num(0.0));
                }
                let (dx, dy) = (i32::from(q[0]) - i32::from(p[0]), i32::from(q[1]) - i32::from(p[1]));
                let dist = dx.abs().max(dy.abs());
                let limit = args.get(2).and_then(num).unwrap_or(if name == "StepAway" { 5.0 } else { 0.0 }) as i32;
                if (name == "StepTo" && dist <= limit) || (name == "StepAway" && dist > limit) {
                    return Ok(Value::Num(0.0));
                }
                let mut d = 0;
                d |= if dy > 0 { NORTH } else if dy < 0 { SOUTH } else { 0 };
                d |= if dx > 0 { EAST } else if dx < 0 { WEST } else { 0 };
                if name == "StepAway" {
                    let (ax, ay) = dir_delta(d);
                    d = 0;
                    d |= if ay < 0 { NORTH } else if ay > 0 { SOUTH } else { 0 };
                    d |= if ax < 0 { EAST } else if ax > 0 { WEST } else { 0 };
                }
                d
            };
            if dir == 0 {
                return Ok(Value::Num(0.0));
            }
            let (dx, dy) = dir_delta(dir);
            let Some(to) = self.turf_at(i32::from(p[0]) + dx, i32::from(p[1]) + dy, i32::from(p[2])) else { return Ok(Value::Num(0.0)) };
            let mover = self.obj(m).ty.zip(vm.find_str(b"Move")).and_then(|(ty, n)| vm.find_proc(ty, n));
            // The flag is 1 or 0 whatever Move() answered (`step_builtins`: the override returns `..()`, 32, and step() gives 1).
            match mover {
                Some(proc) => vm
                    .call_sync(self, proc, Value::Obj(m), vec![Value::Obj(to), Value::Num(dir as f32)])
                    .map(|r| Value::bool(r.truthy()))
                    .map_err(|e| e.message),
                None => {
                    self.move_default(m, Some(to), Some(dir as f32))?;
                    Ok(Value::Num(1.0))
                }
            }
    }

    /// BYOND's default `Move(NewLoc, Dir)` as far as it is built: the mover faces the way it moves (`Dir` when given, else
    /// the direction from its turf to the new one; the scene capture: a mob stepped east faces east, an npc stepped west
    /// faces west, `net-threads.md`), then it is relocated (no Enter/Exit/Cross hooks yet).
    pub(crate) fn move_default(&mut self, o: ObjId, to: Option<ObjId>, dir: Option<f32>) -> HostResult<()> {
        let dir = match dir {
            Some(d) if d != 0.0 => Some(d),
            _ => match (self.coords(o), to.and_then(|t| self.coords(t))) {
                (Some(a), Some(b)) => {
                    let mut d = 0u8;
                    d |= if b[1] > a[1] { 1 } else if b[1] < a[1] { 2 } else { 0 };
                    d |= if b[0] > a[0] { 4 } else if b[0] < a[0] { 8 } else { 0 };
                    (d != 0).then_some(f32::from(d))
                }
                _ => None,
            },
        };
        if let Some(d) = dir {
            let id = self.names.builtin.dir;
            self.set_var(o, Name { id, text: b"dir" }, Value::Num(d))?;
        }
        self.relocate(o, to);
        Ok(())
    }

    /// Start or stop a walk (`walk()`, `walk_to()`, ...): `step` is the builtin it repeats, `target` its object or direction,
    /// `limit` the `min`/`max`. A walk with no object target (`walk_to(A, 0)`, `walk(A, 0)`) stops the mover's walk.
    fn set_walk(&mut self, mover: &Value, step: &'static str, target: Value, limit: Option<Value>, lag: Option<&Value>) -> HostResult<Value> {
        let Value::Obj(m) = mover else { return Ok(Value::Null) };
        let stops = match step {
            "Step" => !target.truthy(),
            "StepRand" => false,
            _ => !matches!(target, Value::Obj(_)),
        };
        if stops {
            self.walks.remove(&m.0);
            return Ok(Value::Null);
        }
        let lag = lag.and_then(num).unwrap_or(0.0).max(0.0);
        let tick = if self.image.world.tick_lag_ms == 0 { 1.0 } else { self.image.world.tick_lag_ms as f32 / 100.0 };
        // The first step is one lag (at least one tick) after the call (host corpus `walk_family`).
        let next = self.time + lag.max(tick);
        self.walks.insert(m.0, crate::world::Walk { step, target, limit, lag, next });
        Ok(Value::Null)
    }

    /// The world time of the next walk step, if any mover walks.
    pub fn next_walk_at(&self) -> Option<f32> {
        self.walks.values().map(|w| w.next).min_by(f32::total_cmp)
    }

    /// Take every walk step due at `now`, in mover order: each is one call of its step builtin (the mover's `Move()`). A walk
    /// whose mover or target object is gone stops (host corpus `walk_family`: `walk_towards` stops when its target is deleted).
    /// Returns the errors the steps raised.
    pub fn step_walks(&mut self, vm: &mut rustydream_bvm::Vm, now: f32) -> Vec<String> {
        let due: Vec<u32> = self.walks.iter().filter(|(_, w)| w.next <= now).map(|(k, _)| *k).collect();
        let tick = if self.image.world.tick_lag_ms == 0 { 1.0 } else { self.image.world.tick_lag_ms as f32 / 100.0 };
        let mut errors = Vec::new();
        for k in due {
            let Some(w) = self.walks.get(&k).cloned() else { continue };
            let gone = |o: &Value, me: &Self| match o {
                Value::Obj(x) => me.objects.get(x.0 as usize).is_none_or(|ob| ob.deleted),
                _ => false,
            };
            if gone(&Value::Obj(ObjId(k)), self) || gone(&w.target, self) {
                self.walks.remove(&k);
                continue;
            }
            let mut args = vec![Value::Obj(ObjId(k))];
            if w.step != "StepRand" {
                args.push(w.target.clone());
            }
            if let Some(l) = w.limit.clone() {
                args.push(l);
            }
            if let Some(cur) = self.walks.get_mut(&k) {
                cur.next = now + w.lag.max(tick);
            }
            if let Err(e) = self.step_builtin(vm, w.step, &args) {
                errors.push(format!("{}: {e}", w.step));
            }
        }
        errors
    }

    /// The proc value of `/T/proc/name` when `T` itself lists it (the image writes underscores as spaces).
    pub(crate) fn own_proc_value(&mut self, t: TypeId, name: &str) -> Option<Value> {
        let a = self.names.intern(name.as_bytes());
        let b = self.names.intern(name.replace('_', " ").as_bytes());
        let procs = &self.types.info(t).procs;
        for id in [a, b] {
            if let Ok(at) = procs.binary_search_by_key(&id, |e| e.0) {
                let first = procs[..=at].partition_point(|e| e.0 < id);
                return Some(Value::Proc(procs[first].1));
            }
        }
        None
    }

    /// Set a variable by name on a real object (declared slot, else an extra).
    pub(crate) fn set_named(&mut self, o: ObjId, name: &[u8], value: Value) {
        let id = self.names.intern(name);
        let ty = self.obj(o).ty;
        if let Some(slot) = ty.and_then(|t| self.var_slot(t, id)) {
            self.set_slot(o, slot, value);
            return;
        }
        self.set_extra(o, id, value);
    }

    /// Write an extra variable of `o` (one with no slot), counting what it holds.
    /// `o` no longer keeps the built-in `id` (it reads its default again); what it held is let go.
    pub(crate) fn clear_extra(&mut self, o: ObjId, id: rustydream_image::StrId) {
        let ob = self.obj_mut(o);
        if let Some(i) = ob.extra.iter().position(|e| e.0 == id) {
            let (_, old) = ob.extra.remove(i);
            self.lists.rc.dec(&old);
        }
    }

    pub(crate) fn set_extra(&mut self, o: ObjId, id: rustydream_image::StrId, value: Value) {
        self.lists.rc.inc(&value);
        let ob = self.obj_mut(o);
        let old = match ob.extra.iter_mut().find(|e| e.0 == id) {
            Some(e) => std::mem::replace(&mut e.1, value),
            None => {
                ob.extra.push((id, value));
                Value::Null
            }
        };
        self.lists.rc.dec(&old);
    }

    /// `image(icon, loc, icon_state, layer, dir)` and its named-argument forms.
    /// An image is a datum: its `loc` is a plain reference, not a location.
    fn make_image(&mut self, op: &str, args: &[Value]) -> HostResult<Value> {
        let image_ty = match self.roots.image {
            Some(t) => t,
            None => return Err("image(): the image has no /image type".into()),
        };
        // Positional arguments, then named ones.
        let mut positional: Vec<Value> = Vec::new();
        let mut named: Vec<(Vec<u8>, Value)> = Vec::new();
        if op == "NewImageArgList" {
            if let Some(Value::List(l)) = args.first() {
                if let Some(list) = self.lists.get(*l) {
                    for (i, item) in list.items.iter().enumerate() {
                        match (&item, list.assoc.as_ref().map(|a| a[i].clone())) {
                            (Value::Str(k), Some(v)) if !v.is_null() => named.push((k.to_vec(), v)),
                            // A positional argument is keyed by its position (`1 = icon, 2 = loc`).
                            (Value::Num(n), Some(v)) if *n >= 1.0 => {
                                let at = *n as usize - 1;
                                if positional.len() <= at {
                                    positional.resize(at + 1, Value::Null);
                                }
                                positional[at] = v;
                            }
                            _ => positional.push(item.clone()),
                        }
                    }
                }
            }
        } else {
            positional = args.to_vec();
        }
        let obj = self.create_object(image_ty);
        self.image_init(obj, image_ty, positional, named);
        Ok(Value::Obj(obj))
    }

    /// The arguments of `image()` or of the built-in `/image/New()` applied to the image `obj`.
    fn image_init(&mut self, obj: ObjId, image_ty: TypeId, mut positional: Vec<Value>, mut named: Vec<(Vec<u8>, Value)>) {
        const ORDER: [&[u8]; 5] = [b"icon", b"loc", b"icon_state", b"layer", b"dir"];
        // A text in the loc place is the icon_state and the arguments after it shift down one (`image(icon, "state", layer)`).
        if matches!(positional.get(1), Some(Value::Str(_))) {
            positional.insert(1, Value::Null);
        }
        let mut text_icon = None;
        for (i, v) in positional.into_iter().enumerate() {
            if let Some(n) = ORDER.get(i) {
                // A text as the icon is an icon_state (a .dmi name too); an icon_state argument overrides it (host corpus
                // `image_text_first`, `overlay_text_state`: `new /mutable_appearance("door")`).
                if i == 0 && matches!(v, Value::Str(_)) {
                    text_icon = Some(v);
                    continue;
                }
                named.push((n.to_vec(), v));
            }
        }
        if let Some(t) = text_icon {
            named.insert(0, (b"icon_state".to_vec(), t));
        }
        // An image, an atom or an atom type as the icon is a template: its appearance vars are copied first and the other
        // arguments override them (host corpus `image_template`). An image's or atom's overlays and underlays are copied too,
        // into lists of the new image's own (host corpus `image_template_overlays`).
        let mut template_obj = None;
        if let Some(at) = named.iter().position(|(k, _)| k == b"icon") {
            let t = named[at].1.clone();
            let atom = self.roots.atom;
            let template = match &t {
                Value::Obj(o) => matches!(self.obj(*o).kind, Kind::Real) && (self.is_obj_of(&t, Some(image_ty)) || self.is_obj_of(&t, atom)),
                Value::Type { ty, .. } => atom.is_some_and(|a| self.types.is_a(*ty, a)),
                _ => false,
            };
            if template {
                if let Value::Obj(o) = &t {
                    template_obj = Some(*o);
                }
                let mut copied = Vec::new();
                for n in APPEARANCE_VARS {
                    let id = self.names.intern(n);
                    let v = match &t {
                        Value::Obj(o) => rustydream_bvm::Host::get_var(self, *o, Name { id, text: n }).unwrap_or(Value::Null),
                        Value::Type { ty, .. } => match self.types.var_default(*ty, id).copied() {
                            Some(c) => self.const_value(&c),
                            None => continue,
                        },
                        _ => continue,
                    };
                    copied.push((n.to_vec(), v));
                }
                named.remove(at);
                copied.extend(named);
                named = copied;
            }
        }
        for (k, v) in named {
            let v = if k == b"icon" {
                match self.appearance_icon_value(v.clone()) {
                    Ok(r) => r,
                    Err(e) => {
                        self.gap(format!("image(): the /icon could not be stored as a resource: {e}"));
                        v
                    }
                }
            } else {
                v
            };
            if k == b"loc" {
                self.obj_mut(obj).loc = match v {
                    Value::Obj(l) => Some(l),
                    _ => None,
                };
            } else {
                self.set_named(obj, &k, v);
            }
        }
        if let Some(from) = template_obj {
            for n in [&b"overlays"[..], b"underlays"] {
                let id = self.names.intern(n);
                let items = match rustydream_bvm::Host::get_var(self, from, Name { id, text: n }) {
                    Ok(Value::List(l)) => self.lists.get(l).cloned().unwrap_or_default(),
                    _ => continue,
                };
                if items.items.is_empty() {
                    continue;
                }
                if let Ok(Value::List(d)) = rustydream_bvm::Host::get_var(self, obj, Name { id, text: n }) {
                    if let Some(mut list) = self.lists.get_mut(d) {
                        list.set_all(items);
                    }
                }
            }
        }
    }

    /// An /icon (an icon value or an /icon datum) as the cache resource an appearance's `icon` holds; any other value as is.
    fn appearance_icon_value(&mut self, v: Value) -> HostResult<Value> {
        let Value::Obj(o) = &v else { return Ok(v) };
        let is_icon = match self.obj(*o).kind {
            Kind::Icon(_) => true,
            Kind::Real => self.types.by_path("/icon").is_some_and(|i| self.is_type(*o, Some(i))),
            _ => false,
        };
        if !is_icon {
            return Ok(v);
        }
        Ok(Value::Res(self.icon_resource(&v)?))
    }

    fn is_appearance_holder(&self, o: ObjId) -> bool {
        let ty = self.obj(o).ty;
        ty.is_some_and(|t| self.roots.atom.is_some_and(|a| self.types.is_a(t, a)) || self.roots.image.is_some_and(|i| self.types.is_a(t, i)))
    }

    /// An /image holding `o`'s look now (the appearance vars and copies of its overlays and underlays), one per distinct look:
    /// equal looks read as the same value, as DreamDaemon's shared appearances do.
    fn appearance_snapshot(&mut self, o: ObjId) -> HostResult<Value> {
        let key = self.appearance_key(o)?;
        if let Some(&snap) = self.appearances.get(&key) {
            if !self.obj(snap).deleted {
                return Ok(Value::Obj(snap));
            }
        }
        let image_ty = self.roots.image.ok_or("the program has no /image type")?;
        let snap = self.create_object(image_ty);
        self.appearance_copy(o, snap)?;
        // The interning table does not hold its snapshots: one nothing names any more is freed and leaves the table
        // (`free_object`), so the table holds only looks in use (it kept every look ever read: 5.7 k images after boot).
        if let Some(old) = self.appearances.insert(key.clone(), snap) {
            self.appearance_of.remove(&old);
        }
        self.appearance_of.insert(snap, key);
        Ok(Value::Obj(snap))
    }

    /// `o`'s look as text: the appearance vars (a matrix by its numbers) and its overlay and underlay items.
    fn appearance_key(&mut self, o: ObjId) -> HostResult<String> {
        use std::fmt::Write;
        let mut key = String::new();
        for n in APPEARANCE_VARS {
            let id = self.names.intern(n);
            let v = rustydream_bvm::Host::get_var(self, o, Name { id, text: n })?;
            match &v {
                Value::Obj(m) if self.is_matrix(&v) => {
                    let m = self.matrix_read(*m)?;
                    let _ = write!(key, "{m:?}|");
                }
                other => {
                    let _ = write!(key, "{other:?}|");
                }
            }
        }
        for n in [&b"overlays"[..], b"underlays"] {
            let id = self.names.intern(n);
            if let Value::List(l) = rustydream_bvm::Host::get_var(self, o, Name { id, text: n })? {
                if let Some(list) = self.lists.get(l) {
                    let _ = write!(key, "{:?}|", list.items);
                }
            }
        }
        Ok(key)
    }

    /// Copy the appearance vars and the overlay and underlay lists of `from` onto `to` (an atom's vars through `set_var`).
    fn appearance_copy(&mut self, from: ObjId, to: ObjId) -> HostResult<()> {
        if !self.is_appearance_holder(from) {
            return Err("appearance: the value is not an appearance".into());
        }
        for n in APPEARANCE_VARS {
            let id = self.names.intern(n);
            if n == b"transform" {
                // A matrix is a datum: the copy gets its own, unless the look has none set (identity), when the copy keeps none
                // either and reads identity like any atom that never set one.
                let held = self.obj(from).extra.iter().find(|e| e.0 == id).map(|e| e.1.clone());
                let m = match held {
                    Some(Value::Obj(m)) if self.is_matrix(&Value::Obj(m)) => Some(self.matrix_read(m)?),
                    _ => None,
                };
                match m {
                    Some(m) if m != [1.0, 0.0, 0.0, 0.0, 1.0, 0.0] => {
                        let v = self.matrix_new(m)?;
                        rustydream_bvm::Host::set_var(self, to, Name { id, text: n }, v)?;
                    }
                    _ => self.clear_extra(to, id),
                }
                continue;
            }
            let v = rustydream_bvm::Host::get_var(self, from, Name { id, text: n })?;
            rustydream_bvm::Host::set_var(self, to, Name { id, text: n }, v)?;
        }
        for n in [&b"overlays"[..], b"underlays"] {
            let id = self.names.intern(n);
            let src = rustydream_bvm::Host::get_var(self, from, Name { id, text: n })?;
            let items = match src {
                Value::List(l) => self.lists.get(l).cloned().unwrap_or_default(),
                _ => DmList::default(),
            };
            let dst = rustydream_bvm::Host::get_var(self, to, Name { id, text: n })?;
            if let Value::List(d) = dst {
                if let Some(mut list) = self.lists.get_mut(d) {
                    list.set_all(items);
                }
            }
        }
        Ok(())
    }

    /// `o.tag = v`: the registry maps the text to `o` and holds `o` while it has a tag (host corpus `lt_refcount_places`,
    /// `lt_tag_holds`: a tagged object nothing else names stays). Called before the variable is written.
    pub(crate) fn register_tag(&mut self, o: ObjId, v: &Value) {
        if self.obj(o).tagged {
            self.tags.retain(|_, t| *t != o);
        }
        let now = matches!(v, Value::Str(s) if !s.is_empty());
        if let Value::Str(s) = v {
            if now {
                self.tags.insert(s.to_vec(), o);
            }
        }
        match (self.obj(o).tagged, now) {
            (false, true) => {
                self.lists.rc.inc_obj(o);
                self.obj_mut(o).tagged = true;
            }
            (true, false) => {
                self.obj_mut(o).tagged = false;
                self.lists.rc.dec_obj(o);
            }
            _ => {}
        }
    }
}

/// `world.realtime`: deciseconds since 2000-01-01 00:00 UTC, from the wall clock.
pub fn byond_realtime() -> f64 {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    (unix - 946_684_800.0) * 10.0
}

/// `time2text(ts, fmt)` in UTC (the runtime has no time zone: `world.timezone` is 0).
/// Tokens: YYYY YY MMM MM Month DDD DD Day hh mm ss; anything else is literal.
pub fn time2text(ts: f64, fmt: &str) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let secs = (ts / 10.0).floor() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 2000-01-01 (shifted to the 0000-03-01 era used by the algorithm).
    let z = days + 946_684_800 / 86_400 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let weekday = (days + 6).rem_euclid(7); // 2000-01-01 was a Saturday
    let (hh, mm, ss) = (rem / 3600, rem / 60 % 60, rem % 60);
    let mut out = String::new();
    let b = fmt.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let rest = &fmt[i..];
        let take = |tok: &str| rest.starts_with(tok);
        if take("YYYY") { out += &format!("{year:04}"); i += 4; }
        else if take("Month") { out += MONTHS[(month - 1) as usize]; i += 5; }
        else if take("MMM") { out += &MONTHS[(month - 1) as usize][..3]; i += 3; }
        else if take("DDD") { out += &DAYS[weekday as usize][..3]; i += 3; }
        else if take("Day") { out += DAYS[weekday as usize]; i += 3; }
        else if take("YY") { out += &format!("{:02}", year.rem_euclid(100)); i += 2; }
        else if take("MM") { out += &format!("{month:02}"); i += 2; }
        else if take("DD") { out += &format!("{day:02}"); i += 2; }
        else if take("hh") { out += &format!("{hh:02}"); i += 2; }
        else if take("mm") { out += &format!("{mm:02}"); i += 2; }
        else if take("ss") { out += &format!("{ss:02}"); i += 2; }
        else {
            let c = rest.chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::time2text;

    #[test]
    fn time2text_formats_known_instants() {
        // 2000-01-01 00:00:00 UTC is realtime 0; a Saturday.
        assert_eq!(time2text(0.0, "YYYY-MM-DD hh:mm:ss"), "2000-01-01 00:00:00");
        assert_eq!(time2text(0.0, "DDD MMM DD"), "Sat Jan 01");
        // 2024-02-29 12:34:56 = 8825 days + 45296 s after the epoch.
        assert_eq!(time2text((8825.0 * 86400.0 + 45296.0) * 10.0, "Day, DD Month YY hh:mm:ss"), "Thursday, 29 February 24 12:34:56");
    }
}

/// The atom vars `animate()` changes; its other named arguments (`time`, `loop`, `easing`, `flags`, `delay`, `tag`) shape the animation.
const ANIMATED_VARS: &[&[u8]] = &[
    b"alpha", b"color", b"dir", b"glide_size", b"icon", b"icon_state", b"infra_luminosity", b"invisibility", b"layer", b"luminosity",
    b"maptext", b"maptext_width", b"maptext_height", b"maptext_x", b"maptext_y", b"pixel_x", b"pixel_y", b"pixel_w", b"pixel_z", b"suffix",
    b"transform",
];

impl World {
    /// `animate()`'s argument package: the target first (positional), then `var = value` pairs. With no object (a step chained onto the
    /// last animation) nothing is set: the last step's end state was set when it was asked for.
    fn animate(&mut self, args: &[Value]) -> HostResult<()> {
        let Some(Value::List(l)) = args.first() else { return Ok(()) };
        let Some(list) = self.lists.get(*l).cloned() else { return Ok(()) };
        // The positional target arrives as the pair (1, A): key 1, value A.
        let target = match list.items.first() {
            Some(Value::Obj(o)) => Some(*o),
            Some(k @ Value::Num(_)) => match list.assoc_get(k) {
                Value::Obj(o) => Some(o),
                _ => None,
            },
            _ => None,
        };
        let Some(target) = target else { return Ok(()) };
        for key in &list.items[1..] {
            let Value::Str(k) = key else { continue };
            if !ANIMATED_VARS.contains(&&k[..]) {
                continue;
            }
            let value = list.assoc_get(key);
            let id = self.names.intern(k);
            rustydream_bvm::Host::set_var(self, target, Name { id, text: k }, value)?;
        }
        Ok(())
    }
}

/// The bytes `text2file()` and `file << x` write for a text: on Windows each newline is written as CR LF, as DreamDaemon does
/// (host corpus `file_line_ends`: "a\nb" is 6 bytes on disk with the line's own newline).
fn text_file_write(text: &[u8]) -> Vec<u8> {
    if !cfg!(windows) {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len() + 8);
    for &b in text {
        if b == b'\n' {
            out.push(b'\r');
        }
        out.push(b);
    }
    out
}

/// The text `file2text()` reads: on Windows DreamDaemon drops every carriage return (host corpus `file_line_ends`: a written
/// "p\r\nq" reads back "p\nq\n").
fn text_file_read(bytes: Vec<u8>) -> Vec<u8> {
    if !cfg!(windows) || !bytes.contains(&b'\r') {
        return bytes;
    }
    bytes.into_iter().filter(|&b| b != b'\r').collect()
}

/// Incoming text for a client: what `<<` wrote and the line break DreamDaemon adds (`official-516.1687-login.json`:
/// `src << "PROBE login"` arrives as `PROBE login\n`).
use rustydream_server::runtime_listener::RuntimeServerCommand;

impl World {
    /// A value as the text a client command carries: text as is, a number as DM prints it, null as nothing.
    pub(crate) fn client_bytes(&mut self, v: Option<&Value>) -> Vec<u8> {
        match v {
            Some(Value::Str(s)) => s.to_vec(),
            Some(Value::Num(n)) => rustydream_bvm::format_number(*n).into_bytes(),
            Some(Value::Obj(o)) => self.obj_text(*o),
            Some(Value::Null) | None => Vec::new(),
            Some(other) => self.path_of(other).unwrap_or_default(),
        }
    }
}

fn client_text(text: &[u8]) -> rustydream_server::runtime_listener::RuntimeServerCommand {
    let mut t = text.to_vec();
    t.push(b'\n');
    rustydream_server::runtime_listener::RuntimeServerCommand::Text { text: t }
}

impl World {
    /// `locate(text)`: a tag, or the reference text `ref()` makes (`[0x2xxxxxx]` an object, `[0x50xxxxxx]` a list, `[0x0cxxxxxx]`
    /// a resource); null otherwise. Also `/client/Topic`'s `hsrc` (the `src=` of a link).
    pub(crate) fn locate_ref_text(&mut self, s: &[u8]) -> Value {
        if let Some(o) = self.tags.get(s) {
            return Value::Obj(*o);
        }
        let t = String::from_utf8_lossy(s).into_owned();
        let hex = t.trim_start_matches('[').trim_end_matches(']').trim_start_matches("0x");
        match u32::from_str_radix(hex, 16) {
            Ok(n) if n >> 24 == 0x2 && self.objects.get((n & 0xff_ffff) as usize).is_some_and(|o| !o.freed) => {
                Value::Obj(ObjId(n & 0xff_ffff))
            }
            Ok(n) if n >> 24 == 0x50 && self.lists.get(ListId(n & 0xff_ffff)).is_some() => Value::List(ListId(n & 0xff_ffff)),
            // A compiled (or loaded) resource's `ref()` (tag 0x0c) gives the resource back: get_icon_dmi_path() reads an icon
            // file's path as `"[locate(REF(icon))]"` (vending_product_forge_matches; host corpus `locate_ref_resource`).
            Ok(n) if n >> 24 == 0x0c => {
                let r = rustydream_image::ResId(n & 0xff_ffff);
                let known = r.index() < self.image.resources.len() || self.dyn_res_of(r).is_some();
                if known { Value::Res(r) } else { Value::Null }
            }
            _ => Value::Null,
        }
    }
}

impl World {
    /// A `/sound` as the client's sound command (`0x006d`, `docs/ui-packets-516.1687.md`): `file` null stops the channel
    /// (index 0xffff); `repeat` and `wait` are base flags 0x00010000 / 0x01000000; volume 0..100 is the byte `v * 255 / 100`;
    /// pan, frequency, priority, status or environment set the 19-byte form (pan -100..100 is `128 + pan * 1.27`, environment
    /// -1 is 0xff); `x`, `y`, `z` or a falloff other than 1 the 26-byte spatial form (the two are exclusive on the wire; the
    /// spatial one wins). The channel byte holds 0..255 (DM allows 1024: higher channels are clamped, noted).
    /// The path of a sound file output with `<<` (a resource or file whose name ends in a sound extension); None otherwise.
    fn sound_file_of(&self, v: &Value) -> Option<String> {
        if !matches!(v, Value::Res(_) | Value::Obj(_)) {
            return None;
        }
        let path = String::from_utf8_lossy(&self.path_of(v)?).replace('\\', "/");
        let ext = path.rsplit('.').next()?.to_ascii_lowercase();
        matches!(ext.as_str(), "ogg" | "wav" | "mid" | "midi" | "mod" | "it" | "s3m" | "xm" | "oxm" | "raw" | "wma" | "aiff" | "mp3")
            .then_some(path)
    }

    /// `client << 'file.wav'`: DreamDaemon sends the 19-byte form with channel 0, full volume and the extension bytes
    /// `01 ff ff 00000000 00 00 ff` (`fixtures/byond-516/sound_file_dd.sh`; `<< sound('file.wav')` is the 9-byte form).
    fn sound_file_command(&mut self, path: String) -> RuntimeServerCommand {
        use rustydream_protocol::ui::{SoundCommand, SoundExtension};
        let command = SoundCommand {
            resource_index: 0,
            flags: 0,
            channel: 0,
            volume_wire: 0xff,
            trailing: 0,
            extension: Some(SoundExtension { marker: 1, pan_wire: 0xff, reserved: 0xff, frequency_bits: 0, priority: 0, status: 0, environment: 0xff }),
            spatial_extension: None,
        };
        if self.net.as_ref().is_some_and(|n| n.trace) {
            eprintln!("[net] sound file {path:?} {command:?}");
        }
        RuntimeServerCommand::Sound { file: Some(path), command }
    }

    pub(crate) fn sound_command(&mut self, snd: ObjId) -> RuntimeServerCommand {
        use rustydream_protocol::ui::{SoundCommand, SoundExtension, SoundSpatialExtension};
        let n = |w: &mut World, name: &[u8], default: f32| match crate::client::var(w, snd, name) {
            Value::Null => default,
            v => v.as_num().unwrap_or(default),
        };
        let file = crate::client::var(self, snd, b"file");
        let path = match file {
            Value::Null => None,
            ref f => self.path_of(f).map(|p| String::from_utf8_lossy(&p).replace('\\', "/")),
        };
        let mut flags = 0;
        if n(self, b"repeat", 0.0) != 0.0 {
            flags |= rustydream_protocol::ui::SOUND_FLAG_REPEAT;
        }
        if n(self, b"wait", 0.0) != 0.0 {
            flags |= rustydream_protocol::ui::SOUND_FLAG_WAIT;
        }
        let channel = n(self, b"channel", 0.0);
        if channel > 255.0 {
            self.gap("note: sound channel above 255 clamped (the wire's channel is one byte)");
        }
        let volume = n(self, b"volume", 100.0).clamp(0.0, 100.0);
        let (pan, frequency, priority, status, environment) =
            (n(self, b"pan", 0.0), n(self, b"frequency", 0.0), n(self, b"priority", 0.0), n(self, b"status", 0.0), n(self, b"environment", -1.0));
        let (x, y, z, falloff) = (n(self, b"x", 0.0), n(self, b"y", 0.0), n(self, b"z", 0.0), n(self, b"falloff", 1.0));
        let spatial = x != 0.0 || y != 0.0 || z != 0.0 || falloff != 1.0;
        let extended = pan != 0.0 || frequency != 0.0 || priority != 0.0 || status != 0.0 || environment != -1.0;
        let command = SoundCommand {
            resource_index: if path.is_none() { u16::MAX } else { 0 },
            flags,
            channel: channel.clamp(0.0, 255.0) as u8,
            volume_wire: (volume * 255.0 / 100.0).round() as u8,
            trailing: 0,
            extension: (extended && !spatial).then(|| SoundExtension {
                marker: 1,
                pan_wire: (128.0 + pan.clamp(-100.0, 100.0) * 1.27).round().clamp(0.0, 255.0) as u8,
                reserved: 0,
                frequency_bits: frequency.to_bits(),
                priority: priority.clamp(0.0, 255.0) as u8,
                status: status.clamp(0.0, 255.0) as u8,
                environment: if environment < 0.0 { 0xff } else { environment.min(254.0) as u8 },
            }),
            spatial_extension: spatial.then(|| SoundSpatialExtension {
                marker: 2,
                x_bits: x.to_bits(),
                y_bits: y.to_bits(),
                z_bits: z.to_bits(),
                falloff_bits: falloff.to_bits(),
            }),
        };
        if self.net.as_ref().is_some_and(|n| n.trace) {
            eprintln!("[net] sound {path:?} {command:?}");
        }
        RuntimeServerCommand::Sound { file: path, command }
    }
}
