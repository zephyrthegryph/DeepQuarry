//! The strings class composition asks for, listed from the inputs the writers read minus link indexes, so the link
//! numbers every one of them (`tools/dmb/doc/incremental_core.md` section 11, E1): the class skeleton strings
//! (`materialize_types_with_roster`: path, display, letter), the member strings (`materialize_members_with_roster`: field
//! and static names, text defaults, native selector names), the header strings (`finalize_headers_with_engine`: the leaf
//! of a reset null name and the first name byte a class's text defaults to) and the configuration strings (the world text
//! fields and the client script).
//!
//! Each list mirrors the branches of its writer exactly: composition counts a string a writer asks for that no list
//! named (`native compose: ... not numbered by the link`); a listed string no writer asks for would be an extra output
//! string, which `dmb-equiv` against the pre-listing compiler's output shows.
use super::*;
use byond_dmb::dmb::ClassInterface;

/// The engine's classes as the class writers see them before any source class is written: path, parent, name and
/// native interface. Decoded once per engine image.
pub(crate) struct EngineClasses {
    classes: HashMap<SymbolId, EngineClass>,
}
struct EngineClass {
    parent: Option<SymbolId>,
    name: Option<Arc<[u8]>>,
    interface: ClassInterface,
    /// The names of the variables the engine class declares (its declarations list): the member writer's
    /// `declarations` before any source record is added.
    declared: HashSet<SymbolId>,
    /// The engine class has builtin overrides (a non-empty overrides row).
    overrides: bool,
}
impl EngineClasses {
    pub(crate) fn of(engine_bytes: &[u8]) -> Result<Arc<Self>, String> {
        static MEMO: std::sync::Mutex<Option<(u128, Arc<EngineClasses>)>> = std::sync::Mutex::new(None);
        let digest = xxhash_rust::xxh3::xxh3_128(engine_bytes);
        let mut memo = MEMO.lock().unwrap_or_else(|error| error.into_inner());
        if let Some((key, classes)) = memo.as_ref() {
            if *key == digest {
                return Ok(Arc::clone(classes));
            }
        }
        let engine = byond_dmb::dmb::Dmb::from_bytes(engine_bytes).map_err(|error| format!("engine classes {error}"))?;
        let path_of = |index: u32| {
            engine
                .classes
                .get(index as usize)
                .and_then(|class| engine.string(class.path_string_id()))
                .map(SymbolId::of_bytes)
        };
        let mut classes = HashMap::with_capacity(engine.classes.len());
        for (class_index, class) in engine.classes.iter().enumerate() {
            let Some(path) = engine.string(class.path_string_id()) else {
                continue;
            };
            let parent = match class.parent_class_id() {
                byond_dmb::ids::NONE => None,
                index => path_of(index),
            };
            let declared = engine
                .class_variable_declarations(class_index)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(variable, _)| engine.variables.get(variable as usize))
                .filter_map(|record| engine.string(record.name))
                .map(SymbolId::of_bytes)
                .collect();
            let overrides = engine.class_builtin_overrides(class_index).is_some_and(|rows| !rows.is_empty());
            classes.insert(
                SymbolId::of_bytes(path),
                EngineClass {
                    parent,
                    name: engine.string(class.name_string_id()).map(Arc::from),
                    interface: class.native_interface(),
                    declared,
                    overrides,
                },
            );
        }
        let classes = Arc::new(Self { classes });
        *memo = Some((digest, Arc::clone(&classes)));
        Ok(classes)
    }
    fn contains(&self, path: SymbolId) -> bool {
        self.classes.contains_key(&path)
    }
}

/// The inputs of the class-side lists: the projection, the engine's classes, the class table order (the supplied
/// `Type` order of the link: the client configuration order reads it) and the project's world name.
pub(crate) struct ClassStringInputs<'a> {
    pub projection: &'a ClassProjection,
    pub symbols: &'a dm_ir::SymbolTable,
    pub engine: Arc<EngineClasses>,
    pub type_order: &'a [Key],
    pub world_name_default: Option<Arc<[u8]>>,
}
/// What the link needs to list the strings composition asks for (`symbolic::link_sources`).
pub(crate) struct CompositionStrings<'a> {
    /// The procedure declaration provenance (`None`: no projection, every procedure is declared).
    pub declarations: Option<&'a BTreeMap<Key, bool>>,
    /// The class side, when the request composes a class projection.
    pub classes: Option<(&'a ClassProjection, Arc<EngineClasses>, Option<Arc<[u8]>>)>,
}

/// The lists: one per class that has strings (keyed by its path), the header strings, the configuration strings and the
/// procedure static strings. Each list is deduplicated and in first-ask order.
#[derive(Default)]
pub(crate) struct ClassStringLists {
    pub classes: Vec<(SymbolId, StringList)>,
    pub headers: StringList,
    pub configuration: StringList,
    pub statics: StringList,
    /// The class-side list rows composition writes (lane 12, `list_demands`): per class (by path, in path order) the
    /// slots it writes (`symbolic::VERB_LIST`, ...), and the world's procedure list and the variable footer.
    pub class_lists: Vec<(SymbolId, Arc<[u32]>)>,
    pub side_lists: Arc<[(crate::symbolic::ClassListOwner, u32)]>,
    /// The link contributors built from these lists (one per class, then the side lists, headers, configuration and
    /// statics), kept with them: a request that reuses the lists reuses its contributors whole (`symbolic.rs`).
    pub link_contributors: std::sync::OnceLock<Arc<[dm_link::session::Contributor]>>,
}
pub(crate) type StringList = Arc<[Arc<[u8]>]>;

/// The inputs of the last listing, held (so their addresses cannot be reused) and compared by identity.
struct ListingMemo {
    types: Arc<[TypeProjection]>,
    fields: Arc<[Arc<FieldProjection>]>,
    statics: Arc<[ProcedureStaticProjection]>,
    membership: Arc<[Key]>,
    engine: Arc<EngineClasses>,
    type_order: Vec<Key>,
    world_name_default: Option<Arc<[u8]>>,
    lists: Arc<ClassStringLists>,
}
static LISTING_MEMO: std::sync::Mutex<Option<ListingMemo>> = std::sync::Mutex::new(None);

#[derive(Default)]
struct List {
    seen: HashSet<Arc<[u8]>>,
    items: Vec<Arc<[u8]>>,
}
impl List {
    fn push(&mut self, bytes: Arc<[u8]>) {
        if self.seen.insert(Arc::clone(&bytes)) {
            self.items.push(bytes);
        }
    }
    fn text(&mut self, text: &str) {
        self.push(Arc::from(text.as_bytes()));
    }
}

/// One list per owner, in first-ask order of the owners.
#[derive(Default)]
struct Owned {
    index: HashMap<SymbolId, usize>,
    lists: Vec<(SymbolId, List)>,
}
impl Owned {
    fn of(&mut self, owner: SymbolId) -> &mut List {
        let next = self.lists.len();
        let index = *self.index.entry(owner).or_insert(next);
        if index == next {
            self.lists.push((owner, List::default()));
        }
        &mut self.lists[index].1
    }
    fn into_lists(self) -> Vec<(SymbolId, StringList)> {
        self.lists
            .into_iter()
            .filter(|(_, list)| !list.items.is_empty())
            .map(|(owner, list)| (owner, list.items.into()))
            .collect()
    }
}

/// The member writer's `scalar`: a text default is a string; nothing else is.
fn scalar_text(value: &DefaultValue) -> Option<&Arc<[u8]>> {
    match value {
        DefaultValue::Scalar(SemanticValue::Text(bytes)) => Some(bytes),
        _ => None,
    }
}

/// Intrinsic fields the member writer stores in the class header without a builtin selector string.
fn header_only_intrinsic(name: &str, declaring_owner: SymbolId) -> bool {
    matches!(
        name,
        "name"
            | "desc"
            | "icon_state"
            | "text"
            | "maptext"
            | "suffix"
            | "icon"
            | "density"
            | "opacity"
            | "layer"
            | "dir"
            | "maptext_width"
            | "maptext_height"
            | "maptext_x"
            | "maptext_y"
            | "mouse_opacity"
            | "animate_movement"
            | "appearance_flags"
    ) || (name == "gender" && declaring_owner == SymbolId::of("/atom"))
}

impl ClassStringInputs<'_> {
    fn text(&self, symbol: SymbolId) -> Option<&str> {
        self.symbols.text(symbol)
    }

    /// The client configuration order the member and header writers use, from the class table order (a type's index is
    /// its position in that order).
    fn client_order(&self) -> Vec<SymbolId> {
        let position: HashMap<SymbolId, u32> = self
            .type_order
            .iter()
            .enumerate()
            .filter_map(|(index, key)| match key {
                Key::Type(path) => Some((*path, index as u32)),
                _ => None,
            })
            .collect();
        let types = self
            .projection
            .types
            .iter()
            .filter_map(|ty| position.get(&ty.path).map(|ordinal| (ty.path, ty.parent, *ordinal)))
            .collect::<Vec<_>>();
        crate::client_projection::configuration_order(SymbolId::of("/client"), &types).unwrap_or_default()
    }

    pub(crate) fn lists(&self) -> ClassStringLists {
        let projection = self.projection;
        let client_order = self.client_order();
        let client_owners: HashSet<SymbolId> = client_order.iter().copied().collect();
        let separate = |field: &FieldProjection| {
            routing::separate_intrinsic_field(field, &client_owners, self.symbols).unwrap_or(false)
        };
        // Parents as the class writers see them: a source class's projected parent, else the engine's.
        let mut parents: HashMap<SymbolId, Option<SymbolId>> = self
            .engine
            .classes
            .iter()
            .map(|(path, class)| (*path, class.parent))
            .collect();
        for ty in projection.types.iter() {
            let parent = ty.parent.filter(|parent| *parent != SymbolId::of("/"));
            parents.insert(ty.path, parent);
        }
        let descends = |mut path: SymbolId, root: SymbolId| {
            let mut steps = 0usize;
            loop {
                if path == root {
                    return true;
                }
                match parents.get(&path).copied().flatten() {
                    Some(parent) if steps < 4096 => {
                        path = parent;
                        steps += 1;
                    }
                    _ => return false,
                }
            }
        };
        let image = SymbolId::of("/image");
        // The engine's /image family and every source descendant of it: a fresh class record of the family has no
        // generated name or text.
        let image_family = |path: SymbolId| self.engine.contains(image) && descends(path, image);
        let interface = |mut path: SymbolId| {
            let mut steps = 0usize;
            loop {
                if let Some(class) = self.engine.classes.get(&path) {
                    return Some(class.interface);
                }
                match parents.get(&path).copied().flatten() {
                    Some(parent) if steps < 4096 => {
                        path = parent;
                        steps += 1;
                    }
                    _ => return None,
                }
            }
        };
        let declared: HashSet<(SymbolId, SymbolId)> = projection
            .fields
            .iter()
            .filter(|field| field.role == FieldRole::Declaration)
            .map(|field| (field.owner, field.name))
            .collect();
        let mob = SymbolId::of("/mob");
        let mut lists = Owned::default();
        // Skeletons: a source class's path, and its display name and letter outside the /image family.
        for ty in projection.types.iter() {
            if routing::separate_type_record(ty.path) || self.engine.contains(ty.path) {
                continue;
            }
            let Some(path) = self.text(ty.path) else {
                continue;
            };
            let list = lists.of(ty.path);
            list.text(path);
            if !image_family(ty.path) {
                let display = path.rsplit('/').next().unwrap_or(path).replace('_', " ");
                let letter = display.chars().take(1).collect::<String>();
                list.text(&display);
                list.text(&letter);
            }
        }
        // Members: declarations (name and text default), then assignments.
        for field in projection.fields.iter() {
            let Some(name) = self.text(field.name) else {
                continue;
            };
            match field.role {
                FieldRole::Declaration => {
                    let list = lists.of(field.owner);
                    list.text(name);
                    if let Some(bytes) = scalar_text(&field.value) {
                        list.push(Arc::clone(bytes));
                    }
                }
                FieldRole::Assignment => {
                    if separate(field) {
                        continue;
                    }
                    let list = lists.of(field.owner);
                    if field.intrinsic && !declared.contains(&(field.declaring_owner, field.name)) {
                        if matches!(field.value, DefaultValue::Transform(_)) {
                            continue;
                        }
                        if let Some(bytes) = scalar_text(&field.value) {
                            list.push(Arc::clone(bytes));
                        }
                        if field.declaring_owner == mob
                            && matches!(name, "sight" | "see_in_dark" | "see_invisible")
                            && descends(field.owner, mob)
                        {
                            continue;
                        }
                        if name == "transform"
                            && matches!(field.value, DefaultValue::Scalar(SemanticValue::Null))
                        {
                            continue;
                        }
                        if !header_only_intrinsic(name, field.declaring_owner) {
                            list.text(name);
                        }
                    } else if let Some(bytes) = scalar_text(&field.value) {
                        list.push(Arc::clone(bytes));
                    }
                }
            }
        }
        let classes = lists.into_lists();
        // Procedure statics: name and text default.
        let mut statics = List::default();
        for local in projection.procedure_statics.iter() {
            if let Some(name) = self.text(local.identity.name) {
                statics.text(name);
            }
            if let Some(bytes) = scalar_text(&local.value) {
                statics.push(Arc::clone(bytes));
            }
        }
        // Configuration: the world's text directives (the project name when no world name is authored) and the last
        // client script text.
        let mut configuration = List::default();
        let world = SymbolId::of("/world");
        let world_values = projection
            .fields
            .iter()
            .filter(|field| field.owner == world && field.intrinsic)
            .filter_map(|field| match &field.value {
                DefaultValue::Scalar(value) => Some((self.text(field.name)?, value)),
                _ => None,
            })
            .collect::<Vec<_>>();
        if let Ok(directives) = crate::world_projection::project(world_values) {
            let named = directives.iter().any(|directive| {
                matches!(
                    directive,
                    crate::world_projection::Directive::Text {
                        field: crate::world_projection::TextField::Name,
                        ..
                    }
                )
            });
            if !named {
                if let Some(name) = &self.world_name_default {
                    configuration.push(Arc::clone(name));
                }
            }
            for directive in directives {
                if let crate::world_projection::Directive::Text { bytes: Some(bytes), .. } = directive {
                    configuration.push(bytes);
                }
            }
        }
        if let Ok(directives) = client_header_directives(&projection.fields, &client_order, self.symbols) {
            if let Some(crate::client_script::Script::Text(bytes)) =
                directives.iter().rev().find_map(|directive| match directive {
                    crate::client_projection::Directive::Script(script) => Some(script),
                    _ => None,
                })
            {
                configuration.push(Arc::clone(bytes));
            }
        }
        // Headers: a reset null name takes the type leaf; a class without an authored text takes the first byte of its
        // name, after the article prefix bytes.
        let mut headers = List::default();
        self.header_strings(&parents, &separate, &image_family, &interface, &mut headers);
        let (class_lists, side_lists) = self.list_demands(&parents, &separate, &descends);
        ClassStringLists {
            classes,
            headers: headers.items.into(),
            configuration: configuration.items.into(),
            statics: statics.items.into(),
            class_lists,
            side_lists,
            link_contributors: std::sync::OnceLock::new(),
        }
    }

    /// The class-side list rows composition writes, mirroring the writers' branches once (lane 12): the member writer
    /// (`materialize_members_with_roster`: declarations, initial values, builtin overrides, procedure and verb lists, the
    /// world's procedure list, the variable footer) and the header writer (`inherit_overrides_retained`: a class whose
    /// parent ends with builtin overrides gets its own inherited overrides list). Every list is one row under
    /// `symbolic::class_list_key`; composition stages the words and writes each listed row once (`ClassLists`).
    #[allow(clippy::type_complexity)]
    fn list_demands(
        &self,
        parents: &HashMap<SymbolId, Option<SymbolId>>,
        separate: &dyn Fn(&FieldProjection) -> bool,
        descends: &dyn Fn(SymbolId, SymbolId) -> bool,
    ) -> (Vec<(SymbolId, Arc<[u32]>)>, Arc<[(crate::symbolic::ClassListOwner, u32)]>) {
        use crate::symbolic::{
            ClassListOwner, DECLARATIONS_LIST, FOOTER_LIST, INITIAL_VALUES_LIST, OVERRIDES_LIST, PROC_LIST, VERB_LIST,
        };
        let projection = self.projection;
        let root = SymbolId::of("/");
        let world = SymbolId::of("/world");
        let mob = SymbolId::of("/mob");
        let mut slots: BTreeMap<SymbolId, std::collections::BTreeSet<u32>> = BTreeMap::new();
        let mut footer = false;
        let mut world_procedures = false;
        // Declarations: every field record of a class (not of the root) extends that class's declarations list; a
        // shared field or a procedure static puts a record in the variable footer.
        let mut declared: HashSet<(SymbolId, SymbolId)> = HashSet::new();
        for record in projection.variable_record_roster().iter() {
            match record {
                VariableRecord::Field(index) => {
                    let field = &projection.fields[index];
                    declared.insert((field.owner, field.name));
                    footer |= field.shared;
                    if field.owner != root {
                        slots.entry(field.owner).or_default().insert(DECLARATIONS_LIST);
                    }
                }
                VariableRecord::ProcedureStatic(_) => footer = true,
            }
        }
        // Assignments: an intrinsic the class does not declare is a header field or a builtin selector default
        // (overrides); anything else is an initial value.
        let engine_declares = |owner: SymbolId, name: SymbolId| {
            self.engine.classes.get(&owner).is_some_and(|class| class.declared.contains(&name))
        };
        let mut member_overrides: HashSet<SymbolId> = HashSet::new();
        for field in projection.fields.iter().filter(|field| field.role == FieldRole::Assignment) {
            if separate(field) {
                continue;
            }
            let declares = declared.contains(&(field.declaring_owner, field.name))
                || engine_declares(field.declaring_owner, field.name);
            if field.intrinsic && !declares {
                if matches!(field.value, DefaultValue::Transform(_)) {
                    continue;
                }
                let Some(name) = self.text(field.name) else {
                    continue;
                };
                if field.declaring_owner == mob
                    && matches!(name, "sight" | "see_in_dark" | "see_invisible")
                    && descends(field.owner, mob)
                {
                    continue;
                }
                if name == "transform" && matches!(field.value, DefaultValue::Scalar(SemanticValue::Null)) {
                    continue;
                }
                if !header_only_intrinsic(name, field.declaring_owner) {
                    member_overrides.insert(field.owner);
                    slots.entry(field.owner).or_default().insert(OVERRIDES_LIST);
                }
            } else {
                slots.entry(field.owner).or_default().insert(INITIAL_VALUES_LIST);
            }
        }
        // Procedure and verb lists: one per owner that has a member method; the world's procedures are the world's list.
        for key in projection.procedure_membership.iter() {
            let (owner, verb) = match *key {
                Key::Proc { owner, .. } => (owner, false),
                Key::Verb { owner, .. } => (owner, true),
                _ => continue,
            };
            if owner == root {
                continue;
            }
            if owner == world {
                world_procedures |= !verb;
                continue;
            }
            slots.entry(owner).or_default().insert(if verb { VERB_LIST } else { PROC_LIST });
        }
        // Inherited overrides: the header writer gives a class it finalizes (not a separate record) a list of its own
        // when its parent's overrides end non-empty: the parent's engine row, its member overrides, or its own
        // inherited list.
        let finalized: HashSet<SymbolId> = projection
            .types
            .iter()
            .filter(|ty| !routing::separate_type_record(ty.path))
            .map(|ty| ty.path)
            .collect();
        let mut ends_with_overrides: HashMap<SymbolId, bool> = HashMap::new();
        for &start in &finalized {
            // Walk up to the first class whose answer is known (or the root), then answer back down.
            let mut chain = Vec::new();
            let mut at = Some(start);
            while let Some(path) = at {
                if ends_with_overrides.contains_key(&path) || chain.len() > 4096 {
                    break;
                }
                chain.push(path);
                at = if finalized.contains(&path) { parents.get(&path).copied().flatten() } else { None };
            }
            let mut inherited = at.and_then(|path| ends_with_overrides.get(&path).copied()).unwrap_or(false);
            for &path in chain.iter().rev() {
                let own = self.engine.classes.get(&path).is_some_and(|class| class.overrides)
                    || member_overrides.contains(&path);
                let parent = if finalized.contains(&path) { parents.get(&path).copied().flatten() } else { None };
                let value = own || (parent.is_some() && inherited);
                ends_with_overrides.insert(path, value);
                inherited = value;
            }
        }
        for &path in &finalized {
            let parent_overrides = parents
                .get(&path)
                .copied()
                .flatten()
                .is_some_and(|parent| ends_with_overrides.get(&parent).copied().unwrap_or_else(|| {
                    self.engine.classes.get(&parent).is_some_and(|class| class.overrides)
                        || member_overrides.contains(&parent)
                }));
            if parent_overrides {
                slots.entry(path).or_default().insert(OVERRIDES_LIST);
            }
        }
        let classes = slots
            .into_iter()
            .map(|(path, slots)| (path, slots.into_iter().collect::<Arc<[u32]>>()))
            .collect();
        let mut side = Vec::new();
        if world_procedures {
            side.push((ClassListOwner::World, PROC_LIST));
        }
        if footer {
            side.push((ClassListOwner::Footer, FOOTER_LIST));
        }
        (classes, side.into())
    }

    /// `lists()`, memoized on the identity of its inputs (one slot): a request whose projection, engine, type order and
    /// world name are the previous request's lists nothing again, and its contributors keep their `Arc`s, so the link
    /// sees them clean by pointer.
    pub(crate) fn shared_lists(&self) -> Arc<ClassStringLists> {
        let projection = self.projection;
        let mut memo = LISTING_MEMO.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(memo) = memo.as_ref() {
            if Arc::ptr_eq(&memo.types, &projection.types)
                && Arc::ptr_eq(&memo.fields, &projection.fields)
                && Arc::ptr_eq(&memo.statics, &projection.procedure_statics)
                && Arc::ptr_eq(&memo.membership, &projection.procedure_membership)
                && Arc::ptr_eq(&memo.engine, &self.engine)
                && memo.type_order.as_slice() == self.type_order
                && memo.world_name_default == self.world_name_default
            {
                dm_profile::detail_note(format_args!("detail link.class_strings memo: reused"));
                return Arc::clone(&memo.lists);
            }
        }
        let lists = Arc::new(self.lists());
        *memo = Some(ListingMemo {
            types: Arc::clone(&projection.types),
            fields: Arc::clone(&projection.fields),
            statics: Arc::clone(&projection.procedure_statics),
            membership: Arc::clone(&projection.procedure_membership),
            engine: Arc::clone(&self.engine),
            type_order: self.type_order.to_vec(),
            world_name_default: self.world_name_default.clone(),
            lists: Arc::clone(&lists),
        });
        lists
    }

    /// The header writer's name and text decisions in parent order (`finalize_headers_with_engine`).
    fn header_strings(
        &self,
        parents: &HashMap<SymbolId, Option<SymbolId>>,
        separate: &dyn Fn(&FieldProjection) -> bool,
        image_family: &dyn Fn(SymbolId) -> bool,
        interface: &dyn Fn(SymbolId) -> Option<ClassInterface>,
        out: &mut List,
    ) {
        let projection = self.projection;
        #[derive(Default)]
        struct Own {
            /// The last authored name: `Some(None)` is null.
            name: Option<Option<Arc<[u8]>>>,
            /// `name` is authored as a scalar (null included).
            name_scalar: bool,
            null_name: bool,
            text: bool,
        }
        let mut own: HashMap<SymbolId, Own> = HashMap::new();
        for field in projection
            .fields
            .iter()
            .filter(|field| field.intrinsic && field.role == FieldRole::Assignment)
        {
            if routing::separate_type_record(field.owner) || separate(field) {
                continue;
            }
            let Some(name) = self.text(field.name) else {
                continue;
            };
            let entry = own.entry(field.owner).or_default();
            let scalar = matches!(field.value, DefaultValue::Scalar(_) | DefaultValue::Transform(_));
            match name {
                "name" => {
                    entry.null_name = matches!(field.value, DefaultValue::Scalar(SemanticValue::Null));
                    match &field.value {
                        DefaultValue::Scalar(SemanticValue::Null) => entry.name = Some(None),
                        DefaultValue::Scalar(SemanticValue::Text(bytes)) => entry.name = Some(Some(Arc::clone(bytes))),
                        _ => {}
                    }
                    entry.name_scalar |= scalar;
                }
                "text" => entry.text |= scalar,
                _ => {}
            }
        }
        let ids: Vec<SymbolId> = projection
            .types
            .iter()
            .filter(|ty| !routing::separate_type_record(ty.path))
            .map(|ty| ty.path)
            .collect();
        let processed: HashSet<SymbolId> = ids.iter().copied().collect();
        // Parent order: a class after its parent when the parent is processed too.
        let mut children: HashMap<SymbolId, Vec<SymbolId>> = HashMap::new();
        let mut ready = std::collections::VecDeque::new();
        for &id in &ids {
            match parents.get(&id).copied().flatten() {
                Some(parent) if processed.contains(&parent) && parent != id => {
                    children.entry(parent).or_default().push(id)
                }
                _ => ready.push_back(id),
            }
        }
        let mut names: HashMap<SymbolId, Option<Arc<[u8]>>> = HashMap::new();
        let mut authored_name: HashSet<SymbolId> = HashSet::new();
        let mut authored_text: HashSet<SymbolId> = HashSet::new();
        while let Some(id) = ready.pop_front() {
            if let Some(next) = children.remove(&id) {
                ready.extend(next);
            }
            let mine = own.get(&id);
            let parent = parents.get(&id).copied().flatten();
            // The name after the skeleton and member writers.
            let mut name = match mine.and_then(|own| own.name.clone()) {
                Some(authored) => authored,
                None => match self.engine.classes.get(&id) {
                    Some(engine) => engine.name.clone(),
                    None if image_family(id) => None,
                    None => self.text(id).map(|path| {
                        Arc::from(path.rsplit('/').next().unwrap_or(path).replace('_', " ").as_bytes())
                    }),
                },
            };
            let own_name = mine.is_some_and(|own| own.name_scalar);
            let inherited_name = parent.is_some_and(|parent| authored_name.contains(&parent));
            let inherited_text = parent.is_some_and(|parent| authored_text.contains(&parent));
            if let Some(parent) = parent {
                if !own_name && inherited_name {
                    name = names.get(&parent).cloned().flatten();
                }
            }
            if own_name && name.is_none() {
                if let Some(path) = self.text(id) {
                    let leaf = path
                        .as_bytes()
                        .rsplit(|&byte| byte == b'/')
                        .next()
                        .unwrap_or_default()
                        .iter()
                        .map(|&byte| if byte == b'_' { b' ' } else { byte })
                        .collect::<Vec<_>>();
                    let leaf: Arc<[u8]> = Arc::from(leaf);
                    out.push(Arc::clone(&leaf));
                    name = Some(leaf);
                }
            }
            if !mine.is_some_and(|own| own.null_name) && (own_name || inherited_name) {
                authored_name.insert(id);
            }
            let text_authored = mine.is_some_and(|own| own.text) || inherited_text;
            if text_authored {
                authored_text.insert(id);
            }
            if !text_authored
                && !matches!(
                    interface(id),
                    Some(ClassInterface::Image | ClassInterface::MutableAppearance)
                )
            {
                if let Some(bytes) = &name {
                    let mut rest: &[u8] = bytes;
                    while rest.starts_with(&[0xff, 0x15]) || rest.starts_with(&[0xff, 0x16]) {
                        rest = &rest[2..];
                    }
                    out.push(Arc::from(rest.first().copied().into_iter().collect::<Vec<_>>()));
                }
            }
            names.insert(id, name);
        }
    }
}
