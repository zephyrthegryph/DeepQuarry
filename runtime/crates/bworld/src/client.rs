//! `/client` objects: a connection logged in to the world (step 2 of `runtime/docs/net-inventory.md`).
//!
//! Only the world thread runs this. The I/O side publishes a [`RuntimeServerEvent::ClientLogin`] at the login point of the
//! bootstrap (after the client's phase-two acknowledgement, as DreamDaemon does); [`login`] makes the `/client` object, runs
//! `/client/New` (the game's, or BYOND's default: find or make the mob, give it the key, run `Login()`), and answers on the
//! connection's queue: first what the login itself produced (`output` to the client, then its verbs), then
//! [`RuntimeServerCommand::LoginComplete`] with the world as the bootstrap describes it. The world encodes nothing; the I/O task
//! turns each command into packets.
//!
//! Identity: the phase-one payload carries no key (`net-inventory.md`, "Login identity"). The key is the operator's:
//! `BWORLD_CLIENT_KEY` (every login gets it), else `Guest-<connection id>`. A test sets [`Clients::key_policy`].
//!
//! Appearance ids: [`AppearanceIds`] interns every appearance the bootstrap describes into dense ids in the order they are
//! first needed (turfs, areas, the view center, the mob). DreamDaemon's ids differ (its mob is 5 in the login capture, where
//! ours is 3: it also numbers appearances it never sends); the replay compares packets with ids mapped one to one.
//!
//! Trace: `BWORLD_NET_TRACE=1` prints each login and logout on the world thread.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;

use rustydream_bvm::{Host, Name, ObjId, Value};
use rustydream_image::{ProcId, TypeId};
use rustydream_protocol::initialization::ClientPhaseOneForm5161687;
use rustydream_server::client_lifecycle::ConnectionId;
use rustydream_server::runtime_listener::{RuntimeLogin, RuntimeLoginMob, RuntimeServerCommand};
use rustydream_server::{RuntimeAppearance, RuntimeAppearanceKind, RuntimeResourceCatalog, RuntimeWorldLayout};
use rustydream_server::mapfeed::{MapFrame, MouseTarget};
use rustydream_server::runtime_listener::MouseValue;
use rustydream_server::runtime_listener::ClientOutbound;

use crate::run::Runner;
use crate::world::{WORLD_OBJ, World};

/// One logged-in connection.
pub struct ClientConn {
    pub connection: ConnectionId,
    /// The `/client` object.
    pub obj: ObjId,
    pub peer: SocketAddr,
    pub key: String,
    pub outbound: ClientOutbound,
    /// The atom the pointer is over (operation 8) and the arguments its MouseEntered got: DreamDaemon calls MouseExited
    /// with those same arguments when the pointer leaves it (`docs/net-threads.md` "Hover").
    pub(crate) hover: Option<(Value, Vec<Value>)>,
    /// The prompt ids of the `winget()`/`winexists()` calls sent and not answered, oldest first: the client's answers carry no
    /// id and come in order.
    pub(crate) wingets: std::collections::VecDeque<u32>,
}

#[derive(Default)]
pub struct Clients {
    pub conns: Vec<ClientConn>,
    /// The key every login gets (`BWORLD_CLIENT_KEY`); `None`: `Guest-<connection id>`.
    pub key_policy: Option<String>,
    /// The resource catalog the listener serves, to describe icons only by a registration the client has.
    pub(crate) catalog: Option<Arc<RuntimeResourceCatalog>>,
    /// Prompts (`input()`, `alert()`) sent and not answered yet, by prompt id: the fiber that asked is parked on the id.
    pub(crate) prompts: BTreeMap<u32, Prompt>,
    pub(crate) next_prompt: u32,
    /// The park request of the host opcode that just ran ([`rustydream_bvm::Host::take_park`]).
    pub(crate) park: Option<u64>,
    /// Connections whose `/client` the world deleted (`del(client)`): logged out at the next network poll
    /// (`Runner::poll_net`), before the closed connection's own event, so a reconnect cannot take the mob first.
    pub(crate) kicked: Vec<(ConnectionId, Value)>,
}

/// One open prompt: the connection it went to, the DM type mask of an `input()` (0 for an alert), the answer once it came.
pub(crate) struct Prompt {
    pub connection: ConnectionId,
    pub type_mask: u32,
    pub answer: Option<Value>,
}

impl Clients {
    pub fn by_obj(&self, o: ObjId) -> Option<&ClientConn> {
        self.conns.iter().find(|c| c.obj == o)
    }

    pub fn by_connection(&self, connection: ConnectionId) -> Option<&ClientConn> {
        self.conns.iter().find(|c| c.connection == connection)
    }
}

pub(crate) fn var(world: &mut World, o: ObjId, name: &[u8]) -> Value {
    let id = world.names.intern(name);
    Host::get_var(world, o, Name { id, text: name }).unwrap_or(Value::Null)
}

pub(crate) fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::Str(s) => Some(String::from_utf8_lossy(s).into_owned()),
        _ => None,
    }
}

fn num_of(v: &Value) -> f32 {
    v.as_num().unwrap_or(0.0)
}

/// A `view` value (`client.view`, `world.view`) as a radius per axis: a number is the radius, `"WxH"` a box.
pub(crate) fn view_radius(v: &Value) -> [u16; 2] {
    match v {
        Value::Num(r) => {
            let r = r.max(0.0).min(127.0) as u16;
            [r, r]
        }
        Value::Str(s) => {
            let s = String::from_utf8_lossy(s);
            let mut it = s.split('x').map(|p| p.trim().parse::<u16>().unwrap_or(15).max(1));
            let (w, h) = (it.next().unwrap_or(15), it.next().unwrap_or(15));
            [(w - 1) / 2, (h - 1) / 2]
        }
        _ => [7, 7],
    }
}

/// BYOND's `ckey()`: the key lowercased with everything but letters and digits removed.
pub fn ckey(key: &str) -> String {
    key.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

fn client_type(world: &World) -> Option<TypeId> {
    world.image.world.client_type.or_else(|| world.types.by_path("/client"))
}

/// The DM-defined proc `name` of `ty` (inherited included); `None` when only BYOND's built-in exists.
fn dm_proc(runner: &mut Runner, ty: TypeId, name: &[u8]) -> Option<ProcId> {
    let id = runner.vm.find_str(name)?;
    runner.vm.find_proc(ty, id)
}

impl World {
    /// The connection that plays `o`: `o` itself when it is a `/client`, else the client of a mob.
    pub(crate) fn client_conn_of(&mut self, o: ObjId) -> Option<usize> {
        if self.clients.conns.is_empty() {
            return None;
        }
        if let Some(i) = self.clients.conns.iter().position(|c| c.obj == o) {
            return Some(i);
        }
        if !self.is_type(o, self.roots.mob) {
            return None;
        }
        match var(self, o, b"client") {
            Value::Obj(c) => self.clients.conns.iter().position(|x| x.obj == c),
            _ => None,
        }
    }

    /// Queue a command for the connection at `index` (a closed connection drops it: its disconnect event follows).
    pub(crate) fn send_client(&self, index: usize, command: RuntimeServerCommand) {
        if let Some(c) = self.clients.conns.get(index) {
            let _ = c.outbound.send(command);
        }
    }

    /// The appearance of atom `o` as the client draws it, from its vars.
    pub(crate) fn atom_appearance(&mut self, o: ObjId, kind: RuntimeAppearanceKind) -> RuntimeAppearance {
        let name = text_of(&var(self, o, b"name")).unwrap_or_default();
        let description = text_of(&var(self, o, b"desc")).unwrap_or_default();
        let icon = match var(self, o, b"icon") {
            Value::Null => None,
            v => {
                let path = self.path_of(&v).map(|p| String::from_utf8_lossy(&p).replace('\\', "/"));
                match path {
                    Some(p) if self.clients.catalog.as_ref().is_some_and(|c| c.registration_for(&p).is_some()) => Some(p),
                    _ => {
                        self.gap("note: login appearance icon has no resource registration (drawn without it)");
                        None
                    }
                }
            }
        };
        let icon_state = text_of(&var(self, o, b"icon_state")).unwrap_or_default();
        let color = text_of(&var(self, o, b"color")).filter(|c| c.starts_with('#') && matches!(c.len(), 7 | 9));
        let text = text_of(&var(self, o, b"text")).and_then(|t| t.bytes().next());
        RuntimeAppearance {
            id: 0,
            kind,
            name,
            description,
            icon,
            icon_state,
            direction: num_of(&var(self, o, b"dir")) as i32,
            opacity: var(self, o, b"opacity").truthy(),
            density: var(self, o, b"density").truthy(),
            luminosity: num_of(&var(self, o, b"luminosity")).clamp(0.0, 255.0) as u8,
            layer_bits: f64::from(num_of(&var(self, o, b"layer"))).to_bits(),
            plane: num_of(&var(self, o, b"plane")) as i16,
            invisibility: num_of(&var(self, o, b"invisibility")).clamp(0.0, 255.0) as u8,
            pixel_x: num_of(&var(self, o, b"pixel_x")) as i16,
            pixel_y: num_of(&var(self, o, b"pixel_y")) as i16,
            pixel_w: num_of(&var(self, o, b"pixel_w")) as i16,
            pixel_z: num_of(&var(self, o, b"pixel_z")) as i16,
            alpha: match var(self, o, b"alpha") {
                Value::Null => 255,
                v => num_of(&v).clamp(0.0, 255.0) as u8,
            },
            color,
            blend_mode: num_of(&var(self, o, b"blend_mode")).clamp(0.0, 255.0) as u8,
            appearance_flags: num_of(&var(self, o, b"appearance_flags")) as u32,
            text,
            client: false,
            verbs: Vec::new(),
            screen_loc: None,
        }
    }

    /// The world as a login bootstrap describes it: settings, map size, and every cell's turf (the map snapshot's grid) and
    /// area, with the appearances they name (ids of the world's table, `mapnet.rs`).
    pub(crate) fn login_layout(&mut self, frame: &MapFrame) -> Result<RuntimeWorldLayout, String> {
        let world_name = text_of(&var(self, WORLD_OBJ, b"name")).unwrap_or_default();
        let status = text_of(&var(self, WORLD_OBJ, b"status")).unwrap_or_default();
        let r = view_radius(&var(self, WORLD_OBJ, b"view"));
        let view_size = [2 * r[0] + 1, 2 * r[1] + 1];
        let [iw, ih, _] = self.image.world.icon_dimensions_format;
        let tick_ms = if self.image.world.tick_lag_ms == 0 { 100 } else { self.image.world.tick_lag_ms };
        let dims = self.dims;
        let mut layout = RuntimeWorldLayout::uniform(dims).map_err(|e| format!("{e:#}"))?;
        layout.world_name = world_name;
        layout.status = status;
        layout.tick_interval_ms = u16::try_from(tick_ms).unwrap_or(u16::MAX);
        layout.icon_dimensions = [if iw == 0 { 32 } else { iw }, if ih == 0 { 32 } else { ih }];
        layout.view_size = view_size;
        // The program's own interface (`world.skin`: its `.dmf`, read from the `.rsc` as DreamDaemon does) and
        // client.script: the client builds its windows from them before the first browse() (docs/net-threads.md
        // "Browser windows").
        if let Some(skin) = self.image.world.skin {
            match self.resource_bytes(&Value::Res(skin)) {
                Ok(bytes) => layout.interface_definition = bytes,
                Err(e) => self.gap(format!("note: the interface (.dmf) is not loaded: {e}")),
            }
        }
        if let Some(script) = self.image.world.client_script {
            layout.client_script = self.image.string(script).to_vec();
        }
        let cells = self.cells.clone();
        let area_of_cell: Vec<Option<ObjId>> = cells.iter().map(|t| t.and_then(|t| self.obj(t).loc)).collect();
        // Area instances are dense by first occurrence in map order; each maps to its area's appearance.
        let mut instance_of: BTreeMap<Option<ObjId>, u32> = BTreeMap::new();
        let mut instances = Vec::with_capacity(cells.len());
        let mut area_appearances = BTreeMap::new();
        for a in &area_of_cell {
            let next = instance_of.len() as u32;
            let instance = *instance_of.entry(*a).or_insert(next);
            if instance == next {
                let appearance = match a {
                    Some(a) => {
                        let ap = self.atom_appearance(*a, RuntimeAppearanceKind::Area);
                        self.map_intern(ap)
                    }
                    None => 0,
                };
                area_appearances.insert(instance, appearance);
            }
            instances.push(instance);
        }
        layout.turf_appearances = frame.snapshot.turfs.to_vec();
        let mut named: Vec<u32> = layout.turf_appearances.iter().chain(area_appearances.values()).copied().collect();
        named.sort_unstable();
        named.dedup();
        layout.appearances = named.into_iter().filter_map(|id| self.map_appearance(id).map(|a| (*a).clone())).collect();
        layout.area_instances = instances;
        layout.area_appearances = area_appearances;
        Ok(layout)
    }
}

/// The key a new connection logs in with (see the module doc).
fn login_key(world: &World, connection: ConnectionId) -> String {
    if let Some(k) = &world.clients.key_policy {
        return k.clone();
    }
    match std::env::var("BWORLD_CLIENT_KEY") {
        Ok(k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => format!("Guest-{}", connection.0),
    }
}

/// `ClientLogin`: make the `/client`, run `/client/New`, answer the I/O task (see the module doc).
pub fn login(
    runner: &mut Runner,
    connection: ConnectionId,
    peer: SocketAddr,
    identity: ClientPhaseOneForm5161687,
    outbound: ClientOutbound,
) {
    let trace = runner.world.net.as_ref().is_some_and(|n| n.trace);
    let Some(ty) = client_type(&runner.world) else {
        runner.world.gap("note: client login refused (the program has no /client type)");
        let _ = outbound.send(RuntimeServerCommand::LoginRefused);
        return;
    };
    let key = login_key(&runner.world, connection);
    // The phase-one payload's persistent token stands in for the computer id (a stable per-installation value).
    let computer_id = match identity {
        ClientPhaseOneForm5161687::NonGuest(p) => p.persistent_client_token.iter().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(*b))),
        _ => 0,
    };
    // `world/IsBanned(key, address, computer_id, type)` before the client exists, as DreamDaemon asks it: a true answer (or a
    // list) refuses the login. One that sleeps (a database read) cannot answer in time and lets the login through, noted.
    if let Some(p) = runner.vm.find_world_proc(b"IsBanned") {
        let args = vec![Value::text(&ckey(&key)), Value::text(&peer.ip().to_string()), Value::text(&computer_id.to_string()), Value::Null];
        match runner.call_now(p, Value::Obj(crate::world::WORLD_OBJ), args) {
            Some(v) if v.truthy() => {
                let reason = match &v {
                    Value::List(l) => runner.world.lists.get(*l).map(|x| {
                        let m = x.assoc_get(&Value::text("message"));
                        if m.is_null() { x.assoc_get(&Value::text("reason")) } else { m }
                    }),
                    _ => None,
                };
                if trace {
                    eprintln!("[net] c{} login refused by world/IsBanned ({reason:?})", connection.0);
                }
                let _ = outbound.send(RuntimeServerCommand::LoginRefused);
                return;
            }
            Some(_) => {}
            None => runner.world.gap("note: world/IsBanned slept or failed at a login (the login goes on)"),
        }
    }
    let c = runner.world.create_object(ty);
    // The client's own var initializers (`var/list/sent_assets = list()`), as DreamDaemon has them before `client/New()`.
    if let Err(e) = runner.vm.init_object(&mut runner.world, c) {
        runner.world.gap(format!("note: /client initializer failed at a login ({})", e.message));
    }
    let w = &mut runner.world;
    // `client.view` starts as `world.view` (a number or "WxH" text; the game's `getviewsize(view)` reads it).
    if matches!(var(w, c, b"view"), Value::Null) {
        let v = var(w, WORLD_OBJ, b"view");
        w.set_named(c, b"view", v);
    }
    w.set_named(c, b"key", Value::text(&key));
    w.set_named(c, b"ckey", Value::text(&ckey(&key)));
    w.set_named(c, b"address", Value::text(&peer.ip().to_string()));
    w.set_named(c, b"computer_id", Value::text(&computer_id.to_string()));
    w.set_named(c, b"byond_version", Value::Num(516.0));
    w.set_named(c, b"byond_build", Value::Num(1687.0));
    w.set_named(c, b"connection", Value::text("seeker"));
    // `client.screen` and `client.images` are lists from the start (`client.screen += S`).
    for name in [&b"screen"[..], b"images"] {
        if matches!(var(w, c, name), Value::Null) {
            let l = w.lists.alloc(rustydream_bvm::DmList::default());
            w.set_named(c, name, Value::List(l));
        }
    }
    w.clients.conns.push(ClientConn { connection, obj: c, peer, key: key.clone(), outbound: outbound.clone(), hover: None, wingets: Default::default() });
    if trace {
        eprintln!("[net] c{} login: key {key:?} from {peer}, /client {:?}", connection.0, c);
    }
    // `/client/New()`: the game's, whose `..()` reaches the default (host `call_parent_vm`), or the default itself.
    let result = match dm_proc(runner, ty, b"New") {
        Some(p) => runner.call_now(p, Value::Obj(c), Vec::new()),
        None => Some(default_client_new(&mut runner.vm, &mut runner.world, c)),
    };
    // A New that returned null refuses the client (one that slept counts as accepted: it goes on in the scheduler).
    if matches!(result, Some(Value::Null)) && !matches!(var(&mut runner.world, c, b"mob"), Value::Obj(_)) {
        if trace {
            eprintln!("[net] c{} /client/New returned null: refused", connection.0);
        }
        runner.world.clients.conns.retain(|x| x.connection != connection);
        let _ = Host::delete_object(&mut runner.world, c);
        if runner.world.clients.conns.is_empty() {
            runner.world.map_stop();
        }
        let _ = outbound.send(RuntimeServerCommand::LoginRefused);
        return;
    }
    match login_answer(runner, c) {
        Ok(answer) => {
            for command in answer.verbs {
                let _ = outbound.send(command);
            }
            let _ = outbound.send(RuntimeServerCommand::LoginComplete(Box::new(answer.login)));
        }
        Err(e) => {
            runner.world.gap(format!("note: client login could not be described ({e})"));
            eprintln!("[net] c{} login failed: {e}", connection.0);
            let _ = outbound.send(RuntimeServerCommand::LoginRefused);
        }
    }
}

struct LoginAnswer {
    verbs: Vec<RuntimeServerCommand>,
    login: RuntimeLogin,
}

/// The client's verbs (its mob's, then its own; a proc once), the bootstrap layout, the view center and the mob.
fn login_answer(runner: &mut Runner, c: ObjId) -> Result<LoginAnswer, String> {
    let w = &mut runner.world;
    let mob = match var(w, c, b"mob") {
        Value::Obj(m) if !w.obj(m).deleted => Some(m),
        _ => None,
    };
    let mut procs: Vec<ProcId> = Vec::new();
    for holder in mob.into_iter().chain(std::iter::once(c)) {
        if let Value::List(l) = var(w, holder, b"verbs") {
            for item in w.lists.get(l).map(|x| x.items.clone()).unwrap_or_default() {
                if let Value::Proc(p) = item {
                    if !procs.contains(&p) {
                        procs.push(p);
                    }
                }
            }
        }
    }
    let mut verbs = Vec::new();
    let mut verb_indices = Vec::new();
    let image = w.image.clone();
    for p in procs {
        let def = &image.procs[p.index()];
        // The verb index on the wire is the proc's index in the program (the probe's one verb is proc 3, and the login
        // capture registers index 3).
        let Ok(index) = u16::try_from(p.index()) else {
            w.gap("note: verb not registered (its proc index does not fit the verb index)");
            continue;
        };
        if !def.params.is_empty() {
            w.gap("note: verb with arguments not registered yet (argument descriptors: step 3)");
            continue;
        }
        let s = |id: Option<rustydream_image::StrId>| id.map(|i| String::from_utf8_lossy(image.string(i)).into_owned()).unwrap_or_default();
        verbs.push(RuntimeServerCommand::RegisterVerb {
            index,
            name: s(def.name),
            description: s(def.desc),
            category: s(def.category),
            arguments: Vec::new(),
            // The ordinary tail's flag byte is 4 for the probe verb; attribute bits 3 and 4 add 0x01 and 0x40 (server crate).
            attributes: 0,
        });
        verb_indices.push(index);
    }
    // The map as this client first sees it (every other client is fed the same snapshot).
    w.map_go_live();
    let frame = w.map_publish(Some(c)).ok_or("the map stream is not live")?;
    let layout = w.login_layout(&frame)?;
    // DreamDaemon's view center: an appearance named "client", text "c", facing south.
    let view_center = RuntimeAppearance {
        id: 0,
        kind: RuntimeAppearanceKind::ViewCenter,
        name: "client".into(),
        description: String::new(),
        icon: None,
        icon_state: String::new(),
        direction: 2,
        opacity: false,
        density: false,
        luminosity: 0,
        layer_bits: 0.0_f64.to_bits(),
        plane: 0,
        invisibility: 0,
        pixel_x: 0,
        pixel_y: 0,
        pixel_w: 0,
        pixel_z: 0,
        alpha: 255,
        color: None,
        blend_mode: 0,
        appearance_flags: 0,
        text: Some(b'c'),
        client: false,
        verbs: Vec::new(),
        screen_loc: None,
    };
    let mut view_center_record = view_center.clone();
    view_center_record.id = w.map_intern(view_center);
    // The mob's appearance is its map row's (the client flag and the client's verbs); a mob off the map gets one made the
    // same way.
    let mob = mob.map(|m| {
        let id = match w.map.as_ref().and_then(|x| x.row(m)) {
            Some(row) => row.appearance,
            None => {
                let mut a = w.atom_appearance(m, RuntimeAppearanceKind::Movable);
                a.client = true;
                a.verbs = verb_indices.clone();
                w.map_intern(a)
            }
        };
        let appearance = w.map_appearance(id).map(|a| (*a).clone()).expect("interned");
        RuntimeLoginMob { appearance }
    });
    Ok(LoginAnswer { verbs, login: RuntimeLogin { layout: Arc::new(layout), view_center: view_center_record, mob, map: Some(frame) } })
}

/// BYOND's default `/client/New()`: the mob whose key is the client's (and that nobody plays), else a new `world.mob`
/// named after the key; the mob gets the key, which runs its `Login()`. Returns the mob.
pub(crate) fn default_client_new(vm: &mut rustydream_bvm::Vm, world: &mut World, c: ObjId) -> Value {
    let key = text_of(&var(world, c, b"key")).unwrap_or_default();
    let mut mob = None;
    let mob_root = world.roots.mob;
    for i in 0..world.objects.len() {
        let o = ObjId(i as u32);
        let rec = world.obj(o);
        if rec.deleted || rec.freed || !matches!(rec.kind, crate::world::Kind::Real) || !world.is_type(o, mob_root) {
            continue;
        }
        if text_of(&var(world, o, b"key")).as_deref() == Some(key.as_str()) && !matches!(var(world, o, b"client"), Value::Obj(_)) {
            mob = Some(o);
            break;
        }
    }
    let mob = match mob {
        Some(m) => m,
        None => {
            let Some(ty) = world.image.world.default_mob.or(mob_root) else {
                world.gap("note: default client/New has no world.mob type");
                return Value::Null;
            };
            match vm.new_sync(world, ty, Vec::new()) {
                Ok(Value::Obj(m)) => {
                    world.set_named(m, b"name", Value::text(&key));
                    m
                }
                Ok(_) => return Value::Null,
                Err(e) => {
                    world.gap(format!("note: default client/New could not make the mob ({})", e.message));
                    return Value::Null;
                }
            }
        }
    };
    world.set_named(mob, b"key", Value::text(&key));
    world.set_named(mob, b"ckey", Value::text(&ckey(&key)));
    world.set_named(mob, b"client", Value::Obj(c));
    world.set_named(c, b"mob", Value::Obj(mob));
    world.set_named(c, b"eye", Value::Obj(mob));
    let login = world.obj(mob).ty.and_then(|t| vm.find_str(b"Login").and_then(|n| vm.find_proc(t, n)));
    match login {
        Some(p) => {
            if let Err(e) = vm.call_sync(world, p, Value::Obj(mob), Vec::new()) {
                world.gap(format!("note: Login() failed at login ({})", e.message));
            }
        }
        None => default_login(world, mob),
    }
    Value::Obj(mob)
}

/// BYOND's default `/mob/Login()`: a mob with no location is put on the first turf (map order) that is not dense and holds
/// nothing dense.
pub(crate) fn default_login(world: &mut World, mob: ObjId) {
    if world.obj(mob).loc.is_some() {
        return;
    }
    let cells = world.cells.clone();
    for t in cells.into_iter().flatten() {
        if var(world, t, b"density").truthy() {
            continue;
        }
        let contents = world.obj(t).contents.clone();
        if contents.into_iter().any(|o| var(world, o, b"density").truthy()) {
            continue;
        }
        world.relocate(mob, Some(t));
        return;
    }
}

/// The client of `connection` and its mob, for input.
fn input_target(runner: &mut Runner, connection: ConnectionId) -> Option<(ObjId, Value)> {
    let c = runner.world.clients.by_connection(connection)?.obj;
    let mob = match var(&mut runner.world, c, b"mob") {
        Value::Obj(m) => Value::Obj(m),
        _ => Value::Null,
    };
    Some((c, mob))
}

fn trace(runner: &Runner) -> bool {
    runner.world.net.as_ref().is_some_and(|n| n.trace)
}

/// A client ran a verb (`0x0002`): the verb proc with `usr` the client's mob and `src` the mob (the client for a `/client`
/// verb). Only a verb the client has (its mob's or its own) runs. Arguments: numbers and text (the forms the captures
/// prove); another form is null.
pub fn invoke_verb(runner: &mut Runner, connection: ConnectionId, verb_index: u16, arguments: Vec<rustydream_protocol::typed_value::OwnedClientTypedValue>) {
    use rustydream_protocol::typed_value::OwnedClientTypedValue as T;
    let Some((c, mob)) = input_target(runner, connection) else { return };
    let p = ProcId(u32::from(verb_index));
    let mut has = false;
    for holder in [mob.clone(), Value::Obj(c)] {
        if let Value::Obj(h) = holder {
            if let Value::List(l) = var(&mut runner.world, h, b"verbs") {
                has |= runner.world.lists.get(l).is_some_and(|x| x.items.iter().any(|v| matches!(v, Value::Proc(q) if *q == p)));
            }
        }
    }
    if !has || p.index() >= runner.world.image.procs.len() {
        runner.world.gap("note: client invoked a verb it does not have (ignored)");
        if trace(runner) {
            eprintln!("[net] c{} verb {verb_index}: not one of the client's verbs", connection.0);
        }
        return;
    }
    let args: Vec<Value> = arguments
        .into_iter()
        .map(|a| match a {
            T::NumberBits(bits) => Value::Num(f32::from_bits(bits)),
            T::Text(t) => Value::bytes(&t),
            _ => {
                runner.world.gap("note: verb argument of an unconverted client form (null)");
                Value::Null
            }
        })
        .collect();
    let owner_is_client = match runner.world.image.procs[p.index()].owner {
        rustydream_image::ProcOwner::Type(t) => client_type(&runner.world).is_some_and(|ct| runner.world.types.is_a(ct, t)) && !runner.world.roots.mob.is_some_and(|m| runner.world.types.is_a(t, m) || runner.world.types.is_a(m, t)),
        _ => false,
    };
    let src = if owner_is_client { Value::Obj(c) } else { mob.clone() };
    if trace(runner) {
        eprintln!("[net] c{} verb {verb_index} ({}) with {} argument(s)", connection.0, runner.world.proc_label(p), args.len());
    }
    runner.call_now_as(p, src, mob, args);
}

/// A movement key (`0x0002` movement form): the client's DM `North()` (...) if it has one, else BYOND's default, which
/// steps the mob that way (`client.Move` when the game overrides it, else the mob's `Move()`).
pub fn movement(runner: &mut Runner, connection: ConnectionId, direction: u16) {
    let Some((c, mob)) = input_target(runner, connection) else { return };
    let name: &[u8] = match direction {
        1 => b"North",
        2 => b"South",
        4 => b"East",
        8 => b"West",
        5 => b"Northeast",
        9 => b"Northwest",
        6 => b"Southeast",
        10 => b"Southwest",
        16 => b"Center",
        _ => {
            runner.world.gap("note: movement in an unknown direction (ignored)");
            return;
        }
    };
    if trace(runner) {
        eprintln!("[net] c{} movement {}", connection.0, String::from_utf8_lossy(name));
    }
    let ty = runner.world.obj(c).ty;
    if let Some(p) = ty.and_then(|t| dm_proc(runner, t, name)) {
        runner.call_now_as(p, Value::Obj(c), mob, Vec::new());
        return;
    }
    let Value::Obj(m) = mob else { return };
    if direction == 16 {
        return;
    }
    // `client.Move(loc, dir)` when the game defines it (CHOMP does: `mob_movement.dm`), with the turf one step that way.
    if let Some(p) = ty.and_then(|t| dm_proc(runner, t, b"Move")) {
        let Some(at) = runner.world.coords(m) else { return };
        let (dx, dy) = match direction {
            1 => (0, 1),
            2 => (0, -1),
            4 => (1, 0),
            8 => (-1, 0),
            5 => (1, 1),
            9 => (-1, 1),
            6 => (1, -1),
            _ => (-1, -1),
        };
        let to = runner.world.turf_at(i32::from(at[0]) + dx, i32::from(at[1]) + dy, i32::from(at[2]));
        let to = to.map_or(Value::Null, Value::Obj);
        runner.call_now_as(p, Value::Obj(c), Value::Obj(m), vec![to, Value::Num(f32::from(direction))]);
        return;
    }
    runner.world.time = runner.now;
    if let Err(e) = runner.world.step_builtin(&mut runner.vm, "Step", &[Value::Obj(m), Value::Num(f32::from(direction))]) {
        runner.world.gap(format!("note: client movement failed ({e})"));
    }
}

/// A browser link (`0x0081`, `byond://?...`): `/client/Topic(href, href_list, hsrc)`, `hsrc` the object the link's `src=`
/// names (`locate()` of it); BYOND's default (no DM `/client/Topic`, or its `..()`) calls `hsrc.Topic(href, href_list)`.
pub fn topic(runner: &mut Runner, connection: ConnectionId, topic: &[u8]) {
    let Some((c, mob)) = input_target(runner, connection) else { return };
    let href = topic.strip_prefix(b"?").unwrap_or(topic);
    if trace(runner) {
        eprintln!("[net] c{} Topic {:?}", connection.0, String::from_utf8_lossy(href));
    }
    let list = runner.vm.params2list(&mut runner.world, href);
    let hsrc = match &list {
        Value::List(l) => {
            let src = runner.world.lists.get(*l).map(|x| x.assoc_get(&Value::text("src")));
            match src {
                Some(Value::Str(t)) => runner.world.locate_ref_text(&t.clone()),
                _ => Value::Null,
            }
        }
        _ => Value::Null,
    };
    let args = vec![Value::bytes(href), list, hsrc];
    let ty = runner.world.obj(c).ty;
    if let Some(p) = ty.and_then(|t| dm_proc(runner, t, b"Topic")) {
        runner.call_now_as(p, Value::Obj(c), mob, args);
        return;
    }
    runner.world.time = runner.now;
    if let Err(e) = client_topic_default(&mut runner.vm, &mut runner.world, &args, mob) {
        runner.world.gap(format!("note: default client/Topic failed ({e})"));
    }
}

/// BYOND's default `/client/Topic(href, href_list, hsrc)`: `hsrc.Topic(href, href_list)` when `hsrc` is a datum, as `usr`.
pub(crate) fn client_topic_default(vm: &mut rustydream_bvm::Vm, world: &mut World, args: &[Value], usr: Value) -> Result<Value, String> {
    let Some(Value::Obj(h)) = args.get(2).cloned() else { return Ok(Value::Null) };
    let Some(p) = world.obj(h).ty.and_then(|t| vm.find_str(b"Topic").and_then(|n| vm.find_proc(t, n))) else {
        return Ok(Value::Null);
    };
    let pass = vec![args.first().cloned().unwrap_or(Value::Null), args.get(1).cloned().unwrap_or(Value::Null)];
    vm.call_sync_as(world, p, Value::Obj(h), usr, pass).map_err(|e| e.message)
}

/// The connection closed: `/client/Del()` (the game's, else the default, which runs the mob's `Logout()`), then the client
/// is gone and its mob has no client.
/// Logs a connection out. `kicked_mob` is the mob of a client the world deleted (`del(client)`), read before the delete
/// (a deleted object's vars read null); `None` for a connection that closed on its own.
pub fn logout(runner: &mut Runner, connection: ConnectionId, kicked_mob: Option<Value>) {
    let Some(i) = runner.world.clients.conns.iter().position(|c| c.connection == connection) else { return };
    let c = runner.world.clients.conns[i].obj;
    if runner.world.net.as_ref().is_some_and(|n| n.trace) {
        eprintln!("[net] c{} logout", connection.0);
    }
    runner.world.prompts_closed(connection);
    let ty = runner.world.obj(c).ty;
    // A client the world deleted (`del(client)`, a kick) already ran its `Del()`.
    let kicked = kicked_mob.is_some() || Host::is_deleted(&runner.world, c);
    if let Some(p) = ty.and_then(|t| dm_proc(runner, t, b"Del")).filter(|_| !kicked) {
        runner.call_now(p, Value::Obj(c), Vec::new());
    }
    let mob = match kicked_mob {
        Some(m) => m,
        None => var(&mut runner.world, c, b"mob"),
    };
    if let Value::Obj(m) = mob {
        // A mob another client has taken since (a reconnect) is not logged out.
        let other = matches!(var(&mut runner.world, m, b"client"), Value::Obj(x) if x != c && !Host::is_deleted(&runner.world, x));
        if !other {
            if let Some(p) = runner.world.obj(m).ty.and_then(|t| dm_proc(runner, t, b"Logout")) {
                runner.call_now(p, Value::Obj(m), Vec::new());
            }
            runner.world.set_named(m, b"client", Value::Null);
        }
    }
    runner.world.clients.conns.retain(|x| x.connection != connection);
    let _ = Host::delete_object(&mut runner.world, c);
    if runner.world.clients.conns.is_empty() {
        runner.world.map_stop();
    }
}

/// The world object of a mouse reference the connection task resolved ([`MouseTarget`]).
fn mouse_object(world: &mut World, target: MouseTarget) -> Value {
    match target {
        MouseTarget::None => Value::Null,
        MouseTarget::Atom(key) => {
            let o = ObjId(key);
            if (o.0 as usize) < world.objects.len() && !world.obj(o).deleted {
                Value::Obj(o)
            } else {
                Value::Null
            }
        }
        MouseTarget::Turf([x, y, z]) => world
            .turf_at(i32::from(x) + 1, i32::from(y) + 1, i32::from(z) + 1)
            .map_or(Value::Null, Value::Obj),
        // Area instances are numbered by first occurrence in map order, as `login_layout` sends them.
        MouseTarget::Area(n) => {
            let mut seen: Vec<ObjId> = Vec::new();
            for t in world.cells.clone().into_iter().flatten() {
                if let Some(a) = world.obj(t).loc {
                    if !seen.contains(&a) {
                        if seen.len() as u32 == n {
                            return Value::Obj(a);
                        }
                        seen.push(a);
                    }
                }
            }
            Value::Null
        }
        MouseTarget::Unresolved { .. } => {
            world.gap("note: mouse reference to something the client was not sent (null)");
            Value::Null
        }
    }
}

fn mouse_value(world: &mut World, v: MouseValue) -> Value {
    match v {
        MouseValue::Null => Value::Null,
        MouseValue::Num(n) => Value::Num(n),
        MouseValue::Text(t) => Value::bytes(&t),
        MouseValue::Target(t) => mouse_object(world, t),
    }
}

/// The `/client` mouse proc an operation runs and how the command's values become its arguments (`object` is the command's
/// header reference). DreamDaemon 516.1687 (`runtime/docs/net-threads.md` "Mouse", `fixtures/byond-516/mouse_target_probe.dm`
/// and `mouse_receiver_probe.dm`): one-target operations pass their first three values as `location, control, params`.
fn mouse_proc(operation: u16) -> Option<&'static [u8]> {
    Some(match operation {
        3 => b"Click",
        4 => b"DblClick",
        5 => b"MouseUp",
        6 => b"MouseDown",
        // Unproven layouts (DreamDaemon ran no proc for any form tried, `docs/net-threads.md` "Mouse and links"): kept on the
        // stock producer's slots so a real client's drop or wheel has a route.
        7 => b"MouseDrop",
        0x1e => b"MouseWheel",
        _ => return None,
    })
}

/// A mouse command (`0x0002` mouse form): the client's DM proc (`/client/Click(object, location, control, params)`, ...)
/// when the game overrides it, else BYOND's default, which calls the atom's own proc; both run as the client's mob.
/// Operation 8 is the pointer over an atom; the server keeps which one (DreamDaemon, probed): over a new atom it calls
/// MouseExited on the old one (with the arguments its MouseEntered got) and MouseEntered on the new one, over the same atom
/// again MouseMove, over nothing (kind 0) MouseExited only. Every value is passed through as the proc's arguments.
pub fn mouse(runner: &mut Runner, connection: ConnectionId, operation: u16, target: MouseTarget, values: Vec<MouseValue>) {
    let Some((c, mob)) = input_target(runner, connection) else { return };
    let object = mouse_object(&mut runner.world, target);
    let mut vals: Vec<Value> = values.into_iter().map(|v| mouse_value(&mut runner.world, v)).collect();
    if operation == 8 {
        let Some(i) = runner.world.clients.conns.iter().position(|x| x.connection == connection) else { return };
        let old = runner.world.clients.conns[i].hover.take();
        let mut calls: Vec<(&'static [u8], Vec<Value>)> = Vec::new();
        match old {
            Some((o, a)) if matches!((&o, &object), (Value::Obj(x), Value::Obj(y)) if x == y) => {
                runner.world.clients.conns[i].hover = Some((o.clone(), a));
                calls.push((b"MouseMove", std::iter::once(o).chain(vals).collect()));
            }
            old => {
                if let Some((o, a)) = old {
                    let gone = matches!(o, Value::Obj(x) if Host::is_deleted(&runner.world, x));
                    if !gone {
                        calls.push((b"MouseExited", std::iter::once(o).chain(a).collect()));
                    }
                }
                if !matches!(object, Value::Null) {
                    runner.world.clients.conns[i].hover = Some((object.clone(), vals.clone()));
                    calls.push((b"MouseEntered", std::iter::once(object.clone()).chain(vals).collect()));
                }
            }
        }
        for (name, args) in calls {
            if trace(runner) {
                eprintln!("[net] c{} mouse {} on {:?}", connection.0, String::from_utf8_lossy(name), args.first());
            }
            mouse_call(runner, c, mob.clone(), name, args);
        }
        return;
    }
    let Some(name) = mouse_proc(operation) else {
        runner.world.gap(format!("note: mouse operation {operation:#x} not routed"));
        if trace(runner) {
            eprintln!("[net] c{} mouse operation {operation:#x}: not routed", connection.0);
        }
        return;
    };
    let arg = |vals: &[Value], i: usize| vals.get(i).cloned().unwrap_or(Value::Null);
    let args: Vec<Value> = match operation {
        // MouseDrop(src_object, over_object, src_location, over_location, src_control, over_control, params): values as the
        // stock producer lays them out (see `mouse_args_two_target`).
        7 => mouse_args_two_target(object.clone(), &mut vals),
        // MouseWheel(object, delta_x, delta_y, location, control, params): the producer sends [control, params, dx, dy].
        0x1e => vec![object.clone(), arg(&vals, 2), arg(&vals, 3), Value::Null, arg(&vals, 0), arg(&vals, 1)],
        _ => vec![object.clone(), arg(&vals, 0), arg(&vals, 1), arg(&vals, 2)],
    };
    if trace(runner) {
        eprintln!("[net] c{} mouse {} on {:?}", connection.0, String::from_utf8_lossy(name), target);
    }
    if matches!(object, Value::Null) {
        return;
    }
    mouse_call(runner, c, mob, name, args);
}

/// One mouse proc: the game's `/client` override, else BYOND's default (the atom's own proc).
fn mouse_call(runner: &mut Runner, c: ObjId, mob: Value, name: &[u8], args: Vec<Value>) {
    let ty = runner.world.obj(c).ty;
    if let Some(p) = ty.and_then(|t| dm_proc(runner, t, name)) {
        runner.call_now_as(p, Value::Obj(c), mob, args);
        return;
    }
    runner.world.time = runner.now;
    let out = client_mouse_default(&mut runner.vm, &mut runner.world, name, &args, mob);
    if let Err(e) = out {
        runner.world.gap(format!("note: mouse {} failed ({e})", String::from_utf8_lossy(name)));
    }
}

/// Values of a two-target command into the `/client/MouseDrop`/`MouseDrag` arguments. Producer slots (static
/// `MouseSourceAndTargetSlots::PINNED_516_1687`): [source x, source y, target reference, target params, source params].
fn mouse_args_two_target(object: Value, vals: &mut [Value]) -> Vec<Value> {
    let get = |i: usize| vals.get(i).cloned().unwrap_or(Value::Null);
    vec![object, get(2), Value::Null, Value::Null, Value::Null, get(3), get(4)]
}

/// BYOND's default `/client` mouse procs: the atom's own proc, with the client's arguments after the object, as `usr`
/// (`/client/Click(object, location, control, params)` calls `object.Click(location, control, params)`; MouseDrop and
/// MouseDrag call `src_object.MouseDrop(over_object, ...)`; MouseWheel `object.MouseWheel(delta_x, ...)`).
pub(crate) fn client_mouse_default(
    vm: &mut rustydream_bvm::Vm,
    world: &mut World,
    name: &[u8],
    args: &[Value],
    usr: Value,
) -> Result<Value, String> {
    let Some(Value::Obj(o)) = args.first().cloned() else { return Ok(Value::Null) };
    let Some(p) = world.obj(o).ty.and_then(|t| vm.find_str(name).and_then(|n| vm.find_proc(t, n))) else {
        return Ok(Value::Null);
    };
    vm.call_sync_as(world, p, Value::Obj(o), usr, args[1..].to_vec()).map_err(|e| e.message)
}

impl World {
    /// Open a prompt on connection `i` and park the running fiber on it; the instruction's value is the answer.
    fn open_prompt(&mut self, i: usize, type_mask: u32, command: impl FnOnce(u32) -> RuntimeServerCommand) -> Value {
        self.clients.next_prompt = self.clients.next_prompt.wrapping_add(1).max(1);
        let id = self.clients.next_prompt;
        let connection = self.clients.conns[i].connection;
        self.clients.prompts.insert(id, Prompt { connection, type_mask, answer: None });
        self.clients.park = Some(u64::from(id));
        if self.net.as_ref().is_some_and(|n| n.trace) {
            eprintln!("[net] c{} prompt {id} opened (type mask {type_mask:#x})", connection.0);
        }
        self.send_client(i, command(id));
        Value::Null
    }

    /// `alert(usr, message, title, b1, b2, b3)` (stack [user, message, title, b1, b2, b3]): an alert on the user's client
    /// (button "Ok" when none is named); the answer is the button's text, null when dismissed. No client: null at once.
    pub(crate) fn prompt_alert(&mut self, args: &[Value]) -> Value {
        let Some(i) = (match args.first() {
            Some(Value::Obj(o)) => self.client_conn_of(*o),
            _ => None,
        }) else {
            self.gap("note: alert() to no client (null)");
            return Value::Null;
        };
        let message = self.client_bytes(args.get(1));
        let title = self.client_bytes(args.get(2));
        let mut buttons: Vec<Vec<u8>> = args.iter().skip(3).filter(|v| !matches!(v, Value::Null)).map(|v| self.client_bytes(Some(v))).collect();
        if buttons.is_empty() {
            buttons.push(b"Ok".to_vec());
        }
        self.open_prompt(i, 0, |prompt_id| RuntimeServerCommand::Alert { prompt_id, title, message, buttons })
    }

    /// `input(usr, message, title, default) as type` (`Input`: stack [user, message, title, default], first operand the DM type
    /// mask): a prompt on the user's client; the answer is the reply converted, null when cancelled. The wire's `input_flags`
    /// is the DM mask itself (`docs/client-packets-516.1687.md`: text 0x4, nullable text 0x84, nullable number 0x88). A choice
    /// list (`in list`, third operand 0x40) goes to the client from an external list source that is not mapped yet: null at
    /// once, noted. No client: null at once.
    pub(crate) fn prompt_input(&mut self, args: &[Value], type_mask: u32, choice_list: bool) -> Value {
        let Some(i) = (match args.first() {
            Some(Value::Obj(o)) => self.client_conn_of(*o),
            _ => None,
        }) else {
            self.gap("note: input() to no client (null)");
            return Value::Null;
        };
        if choice_list {
            self.gap("note: input() in a list not sent (the choice-list source packet is not mapped; null)");
            return Value::Null;
        }
        let message = self.client_bytes(args.get(1));
        let title = self.client_bytes(args.get(2));
        let default_value = self.client_bytes(args.get(3));
        self.open_prompt(i, type_mask, |prompt_id| RuntimeServerCommand::Prompt { prompt_id, title, default_value, message, input_flags: type_mask })
    }

    /// The reply to prompt `id` from `connection`: its answer, which wakes the parked fiber. A reply from another connection, or
    /// to a prompt not open, is ignored (noted).
    pub(crate) fn prompt_reply(&mut self, connection: ConnectionId, id: u32, value: Value) {
        match self.clients.prompts.get_mut(&id) {
            Some(p) if p.connection == connection && p.answer.is_none() => p.answer = Some(value),
            _ => self.gap("note: prompt reply for no open prompt of that client (ignored)"),
        }
    }

    /// `winget(player, control, params)` (`exists` false) and `winexists(player, control)` (true): the query goes to the
    /// player's client and the fiber parks until its answer, the text (`docs/net-threads.md` "winget"; the payloads are
    /// DreamDaemon's: `control NUL params NUL` and a zero u32, and `control NUL` with six bytes ending in 1). No client: null.
    pub(crate) fn winget(&mut self, args: &[Value], exists: bool) -> Value {
        let Some(i) = (match args.first() {
            Some(Value::Obj(o)) => self.client_conn_of(*o),
            _ => None,
        }) else {
            self.gap(if exists { "note: winexists() to no client (null)" } else { "note: winget() to no client (null)" });
            return Value::Null;
        };
        let text = |w: &mut Self, v: Option<&Value>| match v {
            None | Some(Value::Null) => Vec::new(),
            some => w.client_bytes(some),
        };
        let mut payload = text(self, args.get(1));
        payload.push(0);
        if exists {
            payload.extend_from_slice(&[0, 0, 0, 0, 0, 1]);
        } else {
            payload.extend(text(self, args.get(2)));
            payload.extend_from_slice(&[0, 0, 0, 0, 0]);
        }
        let v = self.open_prompt(i, 0, |_| RuntimeServerCommand::Winget { payload });
        if let Some(id) = self.clients.park.map(|p| p as u32) {
            self.clients.conns[i].wingets.push_back(id);
        }
        v
    }

    /// A client's winget answer: it answers the oldest query of that connection. One nobody asked for is dropped (traced).
    pub(crate) fn winget_reply(&mut self, connection: ConnectionId, value: &[u8]) {
        let trace = self.net.as_ref().is_some_and(|n| n.trace);
        let id = self.clients.conns.iter_mut().find(|c| c.connection == connection).and_then(|c| c.wingets.pop_front());
        if trace {
            eprintln!("[net] c{} winget {id:?} answered {:?}", connection.0, String::from_utf8_lossy(value));
        }
        if let Some(id) = id {
            self.prompt_reply(connection, id, Value::bytes(value));
        }
    }

    /// A connection closed: its open prompts answer null.
    pub(crate) fn prompts_closed(&mut self, connection: ConnectionId) {
        for p in self.clients.prompts.values_mut() {
            if p.connection == connection && p.answer.is_none() {
                p.answer = Some(Value::Null);
            }
        }
    }
}

/// A reply to an `input()` prompt: the typed value converted for the prompt's type (a number, text; null when cancelled). A
/// reference answer (an `as mob`/`as obj` prompt) is not resolved yet (null, noted).
pub fn prompt_reply(runner: &mut Runner, connection: ConnectionId, prompt_id: u32, value: rustydream_protocol::typed_value::OwnedClientTypedValue) {
    use rustydream_protocol::typed_value::OwnedClientTypedValue as T;
    let v = match value {
        T::NumberBits(bits) => Value::Num(f32::from_bits(bits)),
        T::Text(t) | T::TaggedFour(t) => {
            // A number prompt's text reply is the number (`as num`: bit 0x8; text is 0x4).
            let mask = runner.world.clients.prompts.get(&prompt_id).map_or(0, |p| p.type_mask);
            match std::str::from_utf8(&t).ok().and_then(|s| s.trim().parse::<f32>().ok()) {
                Some(n) if mask & 0x8 != 0 && mask & 0x4 == 0 => Value::Num(n),
                _ => Value::bytes(&t),
            }
        }
        T::TaggedZero { discriminator: 0, scalar_bits: 0 } => Value::Null,
        other => {
            runner.world.gap("note: prompt reply of an unconverted client form (null)");
            if trace(runner) {
                eprintln!("[net] c{} prompt {prompt_id} reply not converted: {other:?}", connection.0);
            }
            Value::Null
        }
    };
    if trace(runner) {
        eprintln!("[net] c{} prompt {prompt_id} answered {v:?}", connection.0);
    }
    runner.world.prompt_reply(connection, prompt_id, v);
}
