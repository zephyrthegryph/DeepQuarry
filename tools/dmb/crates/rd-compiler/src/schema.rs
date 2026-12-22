//! Collect declarations in encounter order. Bind members only after all
//! contributions, including forward declarations, have been collected.
use super::{lower::ident, Result};
use dm_ir::startup_order::EventKind;
use dm_syntax::{Item, ItemKind, Literal};
use rustydream_image::*;
use foldhash::HashMap;
#[derive(Default)]
pub struct Schema {
    pub map: MapGrid,
    pub instances: Vec<Instance>,
    pub placements: Vec<(InstId, super::lower::Function)>,
    pub skin: Option<ResId>,
    pub resource_paths: Vec<StrId>,
    pub aliases: HashMap<String, ResId>,
    pub header_flags: u32,
    pub world: WorldSettings,
    pub savefile_version: u32,
    pub strings: StringInterner,
    pub types: Vec<TypeDef>,
    pub parents: HashMap<TypeId, String>,
    pub paths: HashMap<String, TypeId>,
    pub jobs: Vec<(usize, usize, Option<TypeId>)>,
    pub globals: Vec<GlobalDef>,
    pub(super) schedule: super::startup::Startup,
    pub startup: super::lower::Function,
    pub paths_for_init: std::collections::BTreeMap<TypeId, super::lower::Function>,
    pub type_statics: HashMap<(TypeId, StrId), GlobalId>,
    pub annotations: HashMap<(Option<TypeId>, StrId), String>,
    // Index directly into each owner's ordered declarations. The order is
    // observable in the VM, but resolving a name need not walk the vector.
    pub field_slots: HashMap<(TypeId, StrId), usize>,
    pub global_ids: HashMap<StrId, GlobalId>,
    particle_fields: std::collections::HashSet<StrId>,
    fields: Vec<(TypeId, String, bool, u32, String, String)>,
}
impl Schema {
    pub fn add_resource(&mut self, alias: &str) -> Result<()> {
        let index = ResId(
            self.resource_paths
                .len()
                .try_into()
                .map_err(|_| "too many assets")?,
        );
        if self.aliases.insert(alias.to_string(), index).is_some() {
            return Err(format!("duplicate asset {alias}"));
        }
        self.resource_paths
            .push(self.strings.intern(alias.as_bytes()));
        Ok(())
    }
    pub(super) fn declare(&mut self, path: &str) -> Result<TypeId> {
        if let Some(id) = self.paths.get(path) {
            return Ok(*id);
        }
        let (owner, name) = path.rsplit_once('/').ok_or("expected type path")?;
        ident(name)?;
        let parent = match path {
            "/datum" | "/world" | "/client" => None,
            "/mob" | "/obj" => Some(self.declare("/atom/movable")?),
            "/turf" | "/area" => Some(self.declare("/atom")?),
            _ if owner.is_empty() => Some(self.declare("/datum")?),
            _ => Some(self.declare(owner)?),
        };
        let id = TypeId(self.types.len().try_into().map_err(|_| "too many types")?);
        if path == "/particles" {
            for name in [
                "width",
                "height",
                "count",
                "spawning",
                "lifespan",
                "fade",
                "fadein",
                "icon",
                "icon_state",
                "color",
                "color_change",
                "position",
                "velocity",
                "gravity",
                "drift",
                "scale",
                "grow",
                "rotation",
                "spin",
                "friction",
                "bound1",
                "bound2",
                "gradient",
                "transform",
            ] {
                self.particle_fields
                    .insert(self.strings.intern(name.as_bytes()));
            }
        }
        self.paths.insert(path.to_owned(), id);
        self.types.push(TypeDef {
            path: self.strings.intern(path.as_bytes()),
            parent,
            dir: 2,
            flags: 4,
            interface: 1,
            mob: if path == "/mob" || path.starts_with("/mob/") {
                Some(MobInfo {
                    key: None,
                    sight: 0,
                    extended_sight: None,
                })
            } else {
                None
            },
            ..Default::default()
        });
        Ok(id)
    }
    pub fn visit(&mut self, parent: &str, item: &Item, offset: usize) -> Result<()> {
        let h = item.header.trim();
        let qualify = |s: &str| {
            if s.starts_with('/') {
                s.to_owned()
            } else {
                format!("{parent}/{s}")
            }
        };
        match item.kind {
            ItemKind::Type => {
                let path = qualify(h.trim_end_matches('/'));
                self.schedule
                    .event(&path, "", EventKind::Type, false, false, None)?;
                self.declare(&path)?;
                for child in &item.children {
                    self.visit(&path, child, offset)?
                }
            }
            ItemKind::Proc | ItemKind::Verb => {
                let path = qualify(h.split_once('(').ok_or("missing signature")?.0.trim());
                let (owner, _) = path.trim_end_matches('/').rsplit_once('/').unwrap();
                let owner = owner
                    .strip_suffix("/proc")
                    .or_else(|| owner.strip_suffix("/verb"))
                    .unwrap_or(owner);
                let ty = if owner.is_empty() {
                    None
                } else {
                    Some(self.declare(owner)?)
                };
                let event = self.schedule.event(
                    owner,
                    path.rsplit('/').next().unwrap_or(""),
                    EventKind::Procedure,
                    path.contains("/proc/") || path.contains("/verb/"),
                    matches!(item.kind, ItemKind::Verb),
                    None,
                )?;
                self.schedule.jobs.push(event);
                self.jobs
                    .push((offset + item.span.start, offset + item.span.end, ty))
            }
            ItemKind::Var | ItemKind::Statement if item.children.is_empty() => {
                let (declaration_text, _) = super::lower::annotated(h)?;
                // Plain field paths cannot nest the assignment. Avoid tokenizing
                // an entire initializer just to find its left-hand side.
                let assignment = declaration_text.find('=').and_then(|at| {
                    let left = &declaration_text[..at];
                    if !declaration_text[at+1..].starts_with('=')
                        && !left.ends_with('/')
                        && !left.contains("//")
                        && left.bytes().all(|b| b.is_ascii_alphanumeric()
                            || matches!(b, b'_' | b'/' | b' ' | b'\t'))
                    {
                        Some(at)
                    } else {
                        dm_syntax::top_level_assignment_index(declaration_text)
                    }
                });
                let (key, array) = super::lower::array_suffix(
                    &declaration_text[..assignment.unwrap_or(declaration_text.len())],
                )?;
                if assignment.is_some() && array.is_some() {
                    return Err("unsupported explicit sized array initializer".into());
                }
                let value = assignment
                    .map(|i| &declaration_text[i + 1..])
                    .or(array.as_deref())
                    .unwrap_or("null");
                let path = qualify(key.trim());
                if path == "/savefile/byond_version" {
                    self.savefile_version = value
                        .trim()
                        .parse()
                        .map_err(|_| "unsupported savefile version")?;
                    return Ok(());
                }
                let (owner, field) = path.rsplit_once('/').unwrap();
                if field == "parent_type" && !owner.is_empty() {
                    let ty = self.declare(owner)?;
                    self.schedule.event(
                        owner,
                        field,
                        EventKind::Parent,
                        false,
                        false,
                        Some(value.trim()),
                    )?;
                    self.parents.insert(ty, value.trim().to_owned());
                    return Ok(());
                }
                let mut annotation = String::new();
                let (owner, declaration, flags) = if let Some((path, spec)) =
                    owner.strip_suffix("/var").map(|p| (p, "")).or_else(|| {
                        owner
                            .split_once("/var/")
                            .map(|(p, _)| (p, &owner[p.len() + 4..]))
                    }) {
                    let mut flags = 0;
                    for part in spec.split('/').skip(1) {
                        match part {
                            "global" | "static" => flags |= 1,
                            "const" => flags |= 2,
                            "tmp" => flags |= 4,
                            _ => {
                                annotation.push('/');
                                annotation.push_str(&ident(part)?);
                            }
                        }
                    }
                    (path, true, flags)
                } else {
                    (owner, false, 0)
                };
                let event =
                    self.schedule
                        .event(owner, field, EventKind::Field, false, false, None)?;
                if owner.is_empty() || flags & 1 != 0 {
                    if !declaration {
                        return Err(format!("unknown assignment {path}"));
                    }
                    let name = self.strings.intern(ident(field)?.as_bytes());
                    let id = GlobalId(
                        self.globals
                            .len()
                            .try_into()
                            .map_err(|_| "too many globals")?,
                    );
                    let context = if owner.is_empty() {
                        None
                    } else {
                        Some(self.declare(owner)?)
                    };
                    if !annotation.is_empty() {
                        self.annotations.insert((context, name), annotation.clone());
                    }
                    let previous = if owner.is_empty() {
                        self.global_ids.insert(name, id)
                    } else {
                        let ty = self.declare(owner)?;
                        self.type_statics.insert((ty, name), id)
                    };
                    if previous.is_some() {
                        return Err(format!("duplicate global {field}"));
                    }
                    let raw = value.trim();
                    let default = match self.constant(raw) {
                        Ok(c) => c,
                        Err(_) => {
                            self.startup
                                .initialize(raw, &annotation, VarRef::Global(id))?;
                            self.schedule
                                .write(event, false, field, &annotation, &self.startup);
                            Const::Hidden(id.0)
                        }
                    };
                    if !owner.is_empty() {
                        let ty = self.declare(owner)?;
                        self.field_slots
                            .entry((ty, name))
                            .or_insert(self.types[ty.index()].var_decls.len());
                        self.types[ty.index()].var_decls.push(VarDecl {
                            name,
                            flags: flags | 1,
                            default,
                        });
                    }
                    self.globals.push(GlobalDef {
                        name,
                        flags: flags | 1,
                        default,
                    });
                    return Ok(());
                }

                let ty = self.declare(owner)?;
                self.fields.push((
                    ty,
                    ident(field)?,
                    declaration,
                    flags,
                    value.trim().to_owned(),
                    annotation,
                ))
            }
            _ => return Err(format!("unsupported declaration {h}")),
        }
        Ok(())
    }
    pub fn has_field(&self, mut id: TypeId, name: StrId) -> bool {
        loop {
            let ty = &self.types[id.index()];
            if self.field_slots.contains_key(&(id, name))
                || (self.particle_fields.contains(&name)
                    && self.paths.get("/particles") == Some(&id))
            {
                return true;
            }
            let Some(p) = ty.parent else { return false };
            id = p;
        }
    }
    fn constant(&mut self, raw: &str) -> Result<Const> {
        // A resolved type path is an initial value, including when accessed
        // via initial(path.field) before any instance is constructed.
        if raw.starts_with('/') && self.paths.contains_key(raw) {
            return super::link::type_value(raw, &self.paths);
        }
        if raw.contains('"') && raw.contains('+') {
            let parsed = dm_syntax::parse_expression(raw);
            if parsed.diagnostics.is_empty() {
                let mut text = Vec::new();
                if parsed
                    .expr
                    .as_ref()
                    .is_some_and(|e| fold_string(e, &mut text))
                {
                    return Ok(Const::Str(self.strings.intern(&text)));
                }
            }
        }
        if let Some(v) = dm_ir::numeric_fold::number_literal(raw) {
            return Ok(Const::Number(v.to_bits()));
        }
        if raw.starts_with(|c: char| c.is_ascii_digit() || "(-+!~".contains(c)) {
            let parsed = dm_syntax::parse_expression(raw);
            if parsed.diagnostics.is_empty() {
                if let Some(f) = parsed.expr.as_ref().and_then(fold) {
                    return Ok(Const::Number(f.to_bits()));
                }
            }
        }
        let value = if raw == "null" {
            Const::Null
        } else {
            match dm_syntax::decode_literal(raw)
                .map_err(|_| format!("nonconstant default {raw}"))?
            {
                Literal::Int(n) => Const::Number((n as f32).to_bits()),
                Literal::Float(n) => Const::Number(n.to_bits()),
                Literal::Resource(path) => Const::Resource(
                    *self
                        .aliases
                        .get(&path)
                        .ok_or_else(|| format!("unresolved asset {path}"))?,
                ),
                Literal::String(s) => Const::Str(self.strings.intern(s.as_bytes())),
                _ => return Err(format!("unsupported initializer {raw}")),
            }
        };
        Ok(value)
    }
    fn inheritance_order(&mut self) -> Result<Vec<usize>> {
        for (ty, path) in &self.parents {
            self.types[ty.index()].parent = if path == "null" {
                None
            } else {
                Some(
                    *self
                        .paths
                        .get(path)
                        .ok_or_else(|| format!("unknown parent {path}"))?,
                )
            };
        }
        let mut state = vec![0; self.types.len()];
        let mut order = Vec::with_capacity(self.types.len());
        let mut trail = Vec::new();
        for i in 0..self.types.len() {
            let mut cursor = Some(i);
            while let Some(j) = cursor {
                match state[j] {
                    1 => return Err(format!("parent_type cycle at type {j}")),
                    2 => break,
                    _ => {}
                }
                state[j] = 1;
                trail.push(j);
                cursor = self.types[j].parent.map(|id| id.index());
            }
            while let Some(j) = trail.pop() {
                state[j] = 2;
                order.push(j);
            }
        }
        Ok(order)
    }
    pub fn bind(&mut self) -> Result<()> {
        for block in rustydream_image::builtin_vars::BLOCKS {
            for name in *block {
                self.strings.intern(name.as_bytes());
            }
        }
        let order = self.inheritance_order()?;
        for (owner, key, decl, flags, _, annotation) in &self.fields {
            if !decl {
                continue;
            }
            let name = self.strings.intern(key.as_bytes());
            if !annotation.is_empty() {
                self.annotations
                    .insert((Some(*owner), name), annotation.clone());
            }
            let ty = &mut self.types[owner.index()];
            if self
                .field_slots
                .insert((*owner, name), ty.var_decls.len())
                .is_some()
            {
                return Err(format!("duplicate field {key}"));
            }
            ty.var_decls.push(VarDecl {
                name,
                flags: *flags,
                default: Const::Null,
            })
        }
        let mut sight = vec![[None; 3]; self.types.len()];
        let mut overrides = vec![0u64; self.types.len()];
        // The runtime installs these values on every atom, even when they
        // equal the ordinary defaults. An explicit zero must beat inheritance.
        let mut own_dir = vec![false; self.types.len()];
        let mut own_layer = vec![false; self.types.len()];
        let mut diagnostics = std::collections::BTreeMap::new();
        for (owner, key, decl, _, raw, annotation) in std::mem::take(&mut self.fields) {
            let outcome = (|| -> Result<()> {
                let name = self.strings.intern(key.as_bytes());
                if !decl && self.paths.get("/world") == Some(&owner) {
                    let v = raw.trim();
                    let number = || v.parse::<u32>().map_err(|_| format!("invalid world {key}"));
                    match key.as_str() {
                        "area" | "turf" | "mob" => {
                            let ty = Some(
                                *self
                                    .paths
                                    .get(v)
                                    .ok_or_else(|| format!("missing world {key} {v}"))?,
                            );
                            match key.as_str() {
                                "area" => self.world.default_area = ty,
                                "turf" => self.world.default_turf = ty,
                                _ => self.world.default_mob = ty,
                            }
                        }
                        "fps" => {
                            self.world.tick_lag_ms =
                                1000u32.checked_div(number()?).ok_or("zero fps")?
                        }
                        "cache_lifespan" => {
                            self.world.cache_lifespan =
                                number()?.try_into().map_err(|_| "cache lifespan range")?
                        }
                        "view" => {
                            let (w, h) = if let Some((w, h)) = v.trim_matches('"').split_once('x') {
                                (
                                    w.parse::<u16>().map_err(|_| "view width")?,
                                    h.parse::<u16>().map_err(|_| "view height")?,
                                )
                            } else {
                                let radius = number()?;
                                if radius > 35 {
                                    return Err("invalid view".into());
                                }
                                let n = radius as u16 * 2 + 1;
                                (n, n)
                            };
                            if w > 255 || h > 255 || u32::from(w) * u32::from(h) > 5041 {
                                return Err("invalid view extent".into());
                            }
                            self.world.view_dimensions = if w == 0 { h / 2 } else { (w << 8) | h };
                        }
                        "name" | "hub" | "hub_password" => {
                            let Const::Str(id) = self.constant(v)? else {
                                return Err(format!("invalid world {key}"));
                            };
                            match key.as_str() {
                                "name" => self.world.name = Some(id),
                                "hub" => self.world.hub = Some(id),
                                _ => self.world.hub_password = Some(id),
                            }
                        }
                        _ => return Err(format!("unsupported world field {key}")),
                    }
                    return Ok(());
                }
                if key == "transform" && !decl && !self.has_field(owner, name) {
                    let ty = &mut self.types[owner.index()];
                    if raw == "null" {
                        ty.transform = None;
                        ty.transform_flag = 0;
                        return Ok(());
                    }
                    let parsed = dm_syntax::parse_expression(&raw);
                    if parsed.diagnostics.is_empty() {
                        if let Some(dm_syntax::Expr {
                            kind: dm_syntax::ExprKind::Call { callee, args },
                            ..
                        }) = parsed.expr
                        {
                            if matches!(&callee.kind,dm_syntax::ExprKind::Ident(id) if id=="matrix")
                                && args.len() == 6
                            {
                                let mut bits = [0; 6];
                                for (slot, arg) in bits.iter_mut().zip(args) {
                                    *slot = fold(&arg).ok_or("nonconstant matrix")?.to_bits()
                                }
                                ty.transform_flag = 1;
                                ty.transform = Some(bits);
                                return Ok(());
                            }
                        }
                    }
                    return Err(format!("unsupported transform {raw}"));
                }
                let value = match self.constant(&raw) {
                    Ok(c) => c,
                    Err(_) if decl || self.has_field(owner, name) => {
                        let init = self.paths_for_init.entry(owner).or_default();
                        init.initialize(
                            &raw,
                            &annotation,
                            VarRef::SetCache(Box::new(VarRef::Src), Box::new(VarRef::Field(name))),
                        )?;
                        Const::Hidden(name.0)
                    }
                    Err(e) => return Err(format!("type {} field {key}: {e}", owner.index())),
                };
                if !decl && !self.has_field(owner, name) {
                    if self.paths.get("/client") == Some(&owner)
                        && matches!(
                            key.as_str(),
                            "script" | "preload_rsc" | "control_freak" | "show_verb_panel"
                        )
                    {
                        let n = if let Const::Number(bits) = &value {
                            f32::from_bits(*bits)
                        } else {
                            f32::NAN
                        };
                        match (key.as_str(), value) {
                            ("control_freak", _) if (0.0..=7.0).contains(&n) => {
                                self.world.control = n as u16
                            }
                            ("show_verb_panel", _) if n == 0. || n == 1. => {
                                self.header_flags =
                                    (self.header_flags & !0x400) | if n == 0. { 0x400 } else { 0 }
                            }
                            ("preload_rsc", Const::Str(id)) => {
                                self.header_flags = (self.header_flags & !0x1800) | 0x800;
                                self.types[owner.index()]
                                    .var_defaults
                                    .push((name, Const::Str(id)));
                            }
                            ("preload_rsc", _) if (0.0..=2.0).contains(&n) => {
                                self.header_flags = (self.header_flags & !0x1800)
                                    | if n == 0. {
                                        0x800
                                    } else if n == 2. {
                                        0x1000
                                    } else {
                                        0
                                    }
                            }
                            ("script", Const::Str(id)) => self.world.client_script = Some(id),
                            ("script", Const::Resource(id)) => {
                                self.world.client_script_files = vec![id]
                            }
                            ("script", Const::Null) => {
                                self.world.client_script = None;
                                self.world.client_script_files.clear();
                            }
                            _ => return Err(format!("invalid client field {key}")),
                        }
                        return Ok(());
                    }
                    if matches!(key.as_str(), "sight" | "see_in_dark" | "see_invisible")
                        && self.types[owner.index()].mob.is_some()
                    {
                        let v = match value {
                            Const::Number(bits) => f32::from_bits(bits),
                            _ => return Err(format!("invalid mob default {key}")),
                        };
                        if !v.is_finite() || v < 0. {
                            return Err(format!("invalid mob default {key}"));
                        }
                        let slot = match key.as_str() {
                            "sight" => 0,
                            "see_in_dark" => 1,
                            _ => 2,
                        };
                        sight[owner.index()][slot] = Some(v as u32);
                        return Ok(());
                    }
                    if key == "gender" {
                        let gender = ["neuter", "male", "female", "plural"]
                            .iter()
                            .position(|word| {
                                value == Const::Str(self.strings.intern(word.as_bytes()))
                            })
                            .ok_or_else(|| format!("invalid gender {value:?}"))?;
                        let mask = 3u64 << 6;
                        overrides[owner.index()] |= mask;
                        let ty = &mut self.types[owner.index()];
                        ty.flags = (ty.flags & !mask) | ((gender as u64) << 6);
                        return Ok(());
                    }
                    let ty = &mut self.types[owner.index()];
                    if let Some(index) =
                        ["maptext_width", "maptext_height", "maptext_x", "maptext_y"]
                            .iter()
                            .position(|v| *v == key)
                    {
                        let Const::Number(bits) = value else {
                            return Err(format!("invalid geometry {key}"));
                        };
                        let v = f32::from_bits(bits);
                        if !(if index < 2 {
                            0.0..=65535.0
                        } else {
                            -32768.0..=32767.0
                        })
                        .contains(&v)
                        {
                            return Err(format!("geometry outside range {key}"));
                        }
                        ty.maptext_geometry[index] = (v as i32) as u16;
                        return Ok(());
                    }

                    if matches!(
                        key.as_str(),
                        "opacity"
                            | "density"
                            | "invisibility"
                            | "luminosity"
                            | "appearance_flags"
                            | "animate_movement"
                            | "mouse_opacity"
                            | "layer"
                            | "dir"
                    ) {
                        let n = match value {
                            Const::Number(bits) => f32::from_bits(bits),
                            Const::Null => 0.,
                            _ => return Err(format!("invalid {key}")),
                        };
                        let (mask, bits) = match key.as_str() {
                            "appearance_flags" => {
                                (u64::from(u32::MAX) << 21, ((n as u32) as u64) << 21)
                            }
                            "animate_movement" if (0.0..=3.0).contains(&n) => (
                                0xc400,
                                ((((n as u64) + 3) & 3) << 14) | if n == 0. { 0x400 } else { 0 },
                            ),
                            "opacity" => (1, (n != 0.) as u64),
                            "density" => (2, ((n != 0.) as u64) << 1),
                            "invisibility" => {
                                ty.var_defaults.push((name, value));
                                (4, ((n == 0.) as u64) << 2)
                            }
                            "luminosity" => {
                                ty.var_defaults.push((name, value));
                                (56, ((n as u64) & 7) << 3)
                            }
                            "mouse_opacity" if (0.0..=2.0).contains(&n) => {
                                (3 << 12, (((n as u64) + 3) & 3) << 12)
                            }
                            "layer" => {
                                own_layer[owner.index()] = true;
                                ty.layer_bits = n.to_bits();
                                return Ok(());
                            }
                            "dir" => {
                                own_dir[owner.index()] = true;
                                ty.dir = n as _;
                                return Ok(());
                            }
                            _ => return Err(format!("unsupported {key} value {n}")),
                        };
                        overrides[owner.index()] |= mask;
                        ty.flags = (ty.flags & !mask) | bits;
                        return Ok(());
                    }
                    if matches!(
                        key.as_str(),
                        "plane"
                            | "alpha"
                            | "pixel_x"
                            | "pixel_y"
                            | "pixel_z"
                            | "pixel_w"
                            | "pixel_step_size"
                            | "step_size"
                            | "glide_size"
                            | "blend_mode"
                            | "infra_luminosity"
                            | "bound_x"
                            | "bound_y"
                            | "bound_width"
                            | "bound_height"
                            | "tag"
                            | "verbs"
                            | "render_target"
                            | "render_source"
                            | "mouse_pointer_icon"
                            | "mouse_drop_zone"
                            | "screen_loc"
                            | "color"
                            | "mouse_over_pointer"
                            | "mouse_drag_pointer"
                            | "mouse_drop_pointer"
                            | "vis_flags"
                            | "mouse_drag_zone"
                    ) {
                        ty.var_defaults.push((name, value));
                        return Ok(());
                    }
                    // Absent optional fields inherit in TypeTable. Retain an
                    // explicit clear as an override, even after a late reopen.
                    if matches!(
                        key.as_str(),
                        "name" | "desc" | "text" | "maptext" | "suffix" | "icon_state" | "icon"
                    ) {
                        ty.builtin_overrides.retain(|(k, _)| *k != name);
                        // A concrete child value supersedes an inherited
                        // explicit clear in the default chain as well.
                        ty.builtin_overrides.push((name, value));
                    }
                    if key == "icon" {
                        ty.icon = match value {
                            Const::Resource(id) => Some(id),
                            Const::Null => None,
                            _ => return Err("unsupported icon default".into()),
                        };
                        return Ok(());
                    }
                    let string = match value {
                        Const::Str(id) => Some(id),
                        Const::Null => None,
                        _ => return Err(format!("unsupported builtin {key}")),
                    };
                    match key.as_str() {
                        "name" => ty.name = string,
                        "desc" => ty.desc = string,
                        "text" => ty.text = string,
                        "maptext" => ty.maptext = string,
                        "suffix" => ty.suffix = string,
                        "icon_state" => ty.icon_state = string,
                        _ => return Err(format!("unknown field {key}")),
                    }
                    return Ok(());
                }
                let ty = &mut self.types[owner.index()];
                if decl {
                    ty.var_decls[self.field_slots[&(owner, name)]].default = value.clone()
                }
                ty.var_defaults.push((name, value));
                Ok(())
            })();
            if let Err(error) = outcome {
                let entry = diagnostics.entry(error).or_insert((0usize, owner));
                entry.0 += 1;
            }
        }
        if !diagnostics.is_empty() {
            let mut rows: Vec<_> = diagnostics.into_iter().collect();
            rows.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
            let details = rows
                .iter()
                .take(30)
                .map(|(error, (count, owner))| {
                    let path = self
                        .paths
                        .iter()
                        .find(|(_, v)| *v == owner)
                        .map(|(p, _)| p.as_str())
                        .unwrap_or("?");
                    format!("{count} x {error} on {path}")
                })
                .collect::<Vec<_>>();
            return Err(format!(
                "{} distinct field errors\n{}",
                rows.len(),
                details.join("\n")
            ));
        }
        // Apply inherited state after late reopens and explicit parent overrides.
        for i in order {
            let mask = overrides[i];
            if let Some(parent) = self.types[i].parent {
                for j in 0..3 {
                    sight[i][j] = sight[i][j].or(sight[parent.index()][j])
                }
            }
            if let Some(mob) = self.types[i].mob.as_mut() {
                let [flags, dark, invisible] = sight[i];
                let flags = flags.unwrap_or(0);
                if flags > 127 || dark.is_some() || invisible.is_some() {
                    mob.sight = (flags as u8) | 128;
                    mob.extended_sight = Some((
                        flags | 128,
                        dark.unwrap_or(2) as u8,
                        invisible.unwrap_or(0) as u8,
                    ));
                } else {
                    mob.sight = flags as u8
                }
            }

            if let Some(parent) = self.types[i].parent {
                if !own_dir[i] {
                    self.types[i].dir = self.types[parent.index()].dir;
                }
                if !own_layer[i] {
                    self.types[i].layer_bits = self.types[parent.index()].layer_bits;
                }
                self.types[i].flags =
                    (self.types[i].flags & mask) | (self.types[parent.index()].flags & !mask);
            }
        }
        Ok(())
    }
}

fn fold(expr: &dm_syntax::Expr) -> Option<f32> {
    use dm_ir::numeric_fold::*;
    use dm_syntax::ExprKind::*;
    match &expr.kind {
        Literal(s) => number_literal(s),
        Group(x) => fold(x),
        Unary { op, value } => fold_unary(op, fold(value)?),
        Binary { op, lhs, rhs } => fold_binary(op, fold(lhs)?, fold(rhs)?),
        _ => None,
    }
}

fn fold_string(e: &dm_syntax::Expr, bytes: &mut Vec<u8>) -> bool {
    use dm_syntax::ExprKind::*;
    match &e.kind {
        Group(e) => fold_string(e, bytes),
        Binary { op, lhs, rhs } if op == "+" => fold_string(lhs, bytes) && fold_string(rhs, bytes),
        Literal(raw) => match dm_syntax::string_literal_parts(raw) {
            Ok(Some((v, slots))) if slots.is_empty() => {
                bytes.extend(v);
                true
            }
            _ => false,
        },
        _ => false,
    }
}
