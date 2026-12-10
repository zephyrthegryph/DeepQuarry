//! The link stage's contributors and the choice between the link session (delta) and the full build.
//!
//! Every request names its contributors in replay order: the base inventory (types, variables, instances, lists,
//! resources, engine strings, field names), each procedure unit with its helpers (`UnitLinkSource`), each initializer
//! (`InitializerLinkSource`). The full build replays all of them into one inventory, completes the procedure and
//! string orders and numbers every key (`LinkTables::build_with_bindings`). The link session (`dm_link::session`)
//! applies only what changed; `DMB_LINK_VERIFY=1` runs the full build beside it and reports every difference as a
//! `native link delta mismatch` line.
use super::*;
use dm_link::session::{Contributor, ContributorId, ContributorSource, SessionInput};
use dm_link::Table;
use std::collections::HashSet;

/// Spellings of identity symbols, shared within a request (many units have one owner).
#[derive(Default)]
pub(super) struct Spellings(std::collections::HashMap<SymbolId, Arc<[u8]>>);
impl Spellings {
    pub(super) fn of(&mut self, symbols: &SymbolTable, id: SymbolId) -> (SymbolId, Arc<[u8]>) {
        let bytes = self.0.entry(id).or_insert_with(|| {
            Arc::from(
                symbols
                    .text(id)
                    .expect("spelling checked before contribution publication")
                    .as_bytes(),
            )
        });
        (id, Arc::clone(bytes))
    }
}

/// The debug path strings a body's origins add (`append_debug_inventory`), each distinct path once.
pub(super) fn debug_rows(origins: &crate::debug_sources::FrozenDebugOrigins, rows: &mut LinkInventory) {
    for path in origins.paths() {
        let bytes: Arc<[u8]> = Arc::from(Arc::clone(path));
        let id = SymbolId::of_bytes(&bytes);
        rows.spellings.push((id, Arc::clone(&bytes)));
        rows.entries.push(Entry {
            key: Key::String(id),
            content: bytes.into(),
        });
    }
}

/// String rows for strings composition asks for (`incremental_core.md` section 11, E1): each a spelled `Key::String`.
pub(crate) fn string_rows(strings: impl IntoIterator<Item = Arc<[u8]>>, rows: &mut LinkInventory) {
    for bytes in strings {
        let id = SymbolId::of_bytes(&bytes);
        rows.spellings.push((id, Arc::clone(&bytes)));
        rows.entries.push(Entry {
            key: Key::String(id),
            content: bytes.into(),
        });
    }
}

/// Variable record rows of one procedure-table row's frame (lane 11, N1): record `slot` of `owner` is
/// `local_variable_key(owner, slot)`, in the order composition writes them (locals, then arguments or formals).
pub(crate) fn variable_rows<'a>(owner: Key, names: impl IntoIterator<Item = &'a str>, rows: &mut LinkInventory) {
    for (slot, name) in names.into_iter().enumerate() {
        rows.entries.push(Entry {
            key: super::local_variable_key(owner, slot as u32),
            content: super::local_variable_content(name),
        });
    }
}

/// The three list rows composition writes for one procedure-table row (code, locals, arguments), as link rows
/// (lane 11, N2).
pub(crate) fn procedure_list_rows(owner: Key, rows: &mut LinkInventory) {
    for slot in [super::CODE_LIST, super::LOCALS_LIST, super::ARGUMENTS_LIST] {
        rows.entries.push(Entry {
            key: super::procedure_list_key(owner, slot),
            content: super::procedure_list_content(slot),
        });
    }
}

/// A contributor that adds only strings composition asks for: one class's skeleton and member strings, the header
/// strings, the configuration strings or the procedure static strings. Its list is computed every request (slice C makes
/// it retained); it is clean when the list is equal.
pub(crate) struct StringListSource {
    pub(crate) strings: Arc<[Arc<[u8]>]>,
}
impl ContributorSource for StringListSource {
    fn rows(&self, rows: &mut LinkInventory) {
        string_rows(self.strings.iter().cloned(), rows);
    }
    fn same_as(&self, previous: &dyn ContributorSource) -> bool {
        previous
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|previous| Arc::ptr_eq(&previous.strings, &self.strings) || previous.strings == self.strings)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn stored_digest(&self) -> Option<u128> {
        Some(dm_link::session::rows_digest(self))
    }
}

/// One class's contributor (lane 12): the strings composition asks for on its behalf (E1) and the class-side list rows it
/// writes (`string_demands::list_demands`), each `Key::ListRow` under `symbolic::class_list_key`. Clean when both lists are
/// equal.
pub(crate) struct ClassLinkSource {
    pub(crate) path: dm_ir::SymbolId,
    pub(crate) strings: Arc<[Arc<[u8]>]>,
    pub(crate) lists: Arc<[u32]>,
}
impl ContributorSource for ClassLinkSource {
    fn rows(&self, rows: &mut LinkInventory) {
        string_rows(self.strings.iter().cloned(), rows);
        class_list_rows(self.lists.iter().map(|&slot| (super::ClassListOwner::Class(self.path), slot)), rows);
    }
    fn same_as(&self, previous: &dyn ContributorSource) -> bool {
        previous.as_any().downcast_ref::<Self>().is_some_and(|previous| {
            previous.path == self.path
                && (Arc::ptr_eq(&previous.strings, &self.strings) || previous.strings == self.strings)
                && (Arc::ptr_eq(&previous.lists, &self.lists) || previous.lists == self.lists)
        })
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn stored_digest(&self) -> Option<u128> {
        Some(dm_link::session::rows_digest(self))
    }
}

/// The class side's lists that belong to no class: the world's procedure list and the variable footer (lane 12).
pub(crate) struct SideListSource {
    pub(crate) lists: Arc<[(super::ClassListOwner, u32)]>,
}
impl ContributorSource for SideListSource {
    fn rows(&self, rows: &mut LinkInventory) {
        class_list_rows(self.lists.iter().copied(), rows);
    }
    fn same_as(&self, previous: &dyn ContributorSource) -> bool {
        previous
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|previous| Arc::ptr_eq(&previous.lists, &self.lists) || previous.lists == self.lists)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn stored_digest(&self) -> Option<u128> {
        Some(dm_link::session::rows_digest(self))
    }
}

fn class_list_rows(lists: impl IntoIterator<Item = (super::ClassListOwner, u32)>, rows: &mut LinkInventory) {
    for (owner, slot) in lists {
        rows.entries.push(Entry {
            key: super::class_list_key(owner, slot),
            content: super::class_list_content(slot),
        });
    }
}

/// One section of the base inventory (`LinkInventory::section_ranges`: the rows one producer added) as a contributor.
/// The base is rebuilt every request, so a section is clean when it is the same range of the same base or, the usual
/// case, when its rows are equal to the rows the section added last time (a slice comparison: no row map is built). Only
/// a section whose rows changed is diffed row by row (doc `incremental_core.md` section 12, slice a).
pub(super) struct BaseLinkSource {
    pub(super) inventory: Arc<LinkInventory>,
    pub(super) entries: std::ops::Range<usize>,
    pub(super) spellings: std::ops::Range<usize>,
    pub(super) slots: std::ops::Range<usize>,
}
impl BaseLinkSource {
    fn entry_rows(&self) -> &[dm_link::Entry] {
        &self.inventory.entries[self.entries.clone()]
    }
    fn spelling_rows(&self) -> &[(SymbolId, Arc<[u8]>)] {
        &self.inventory.spellings[self.spellings.clone()]
    }
    fn slot_rows(&self) -> &[dm_link::SlotAlias] {
        &self.inventory.slots[self.slots.clone()]
    }
}
impl ContributorSource for BaseLinkSource {
    fn rows(&self, rows: &mut LinkInventory) {
        rows.entries.extend(self.entry_rows().iter().cloned());
        rows.spellings.extend(self.spelling_rows().iter().cloned());
        rows.slots.extend(self.slot_rows().iter().copied());
    }
    fn same_as(&self, previous: &dyn ContributorSource) -> bool {
        let Some(previous) = previous.as_any().downcast_ref::<Self>() else {
            return false;
        };
        if Arc::ptr_eq(&previous.inventory, &self.inventory)
            && previous.entries == self.entries
            && previous.spellings == self.spellings
            && previous.slots == self.slots
        {
            return true;
        }
        let (old, new) = (previous.entry_rows(), self.entry_rows());
        old.len() == new.len()
            && previous.spelling_rows() == self.spelling_rows()
            && previous.slot_rows() == self.slot_rows()
            && old.iter().zip(new).all(|(old, new)| old.key == new.key && old.content == new.content)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn stored_digest(&self) -> Option<u128> {
        Some(dm_link::session::rows_digest(self))
    }
    fn row_slices(&self) -> Option<dm_link::session::RowSlices<'_>> {
        Some(dm_link::session::RowSlices {
            entries: self.entry_rows(),
            spellings: self.spelling_rows(),
            slots: self.slot_rows(),
        })
    }
}

/// The contributor id of base section `index` (`Base(0..=3)` name the base and the composition string lists).
const BASE_SECTION_IDS: u32 = 16;

/// The link session's previous contributors in replay order, for handing an unchanged contributor its previous source
/// allocation back: the session then passes it by position, without a lookup (`LinkSession::order`). The request's
/// contributors follow the base inventory's sections, which `link_tables` puts first.
/// A contributor away from its previous position (one was added or removed before it) is found by id among the session's
/// contributors, so the session's aligned walk still meets it as the same allocation.
pub(super) struct PreviousOrder {
    order: Option<Arc<[Contributor]>>,
    held: Option<dm_link::ShardedMap<ContributorId, Arc<dyn ContributorSource>>>,
    offset: usize,
}
impl PreviousOrder {
    pub(super) fn of(bindings: Option<&dm_link::RetainedBindings>) -> Self {
        let order = bindings.and_then(dm_link::RetainedBindings::contributor_order);
        let held = bindings.and_then(dm_link::RetainedBindings::contributor_sources);
        let offset = order.as_ref().map_or(0, |order| {
            order
                .iter()
                .take_while(|held| matches!(held.id, ContributorId::Base(id) if id >= BASE_SECTION_IDS))
                .count()
        });
        Self { order, held, offset }
    }
    /// The previous source of `id` when `same` accepts it: the one at the request's contributor `position`, else the
    /// session's source of that id.
    pub(super) fn at(
        &self,
        position: usize,
        id: ContributorId,
        same: impl FnOnce(&Arc<dyn ContributorSource>) -> bool,
    ) -> Option<Arc<dyn ContributorSource>> {
        let held = match self.order.as_ref()?.get(self.offset + position) {
            Some(held) if held.id == id => Arc::clone(&held.source),
            _ => Arc::clone(self.held.as_ref()?.get(&id)?),
        };
        same(&held).then_some(held)
    }
    /// `source`, or the previous source at `position` when that adds exactly its rows (`ContributorSource::same_as`).
    pub(super) fn reuse(
        &self,
        position: usize,
        id: ContributorId,
        source: Arc<dyn ContributorSource>,
    ) -> Arc<dyn ContributorSource> {
        self.at(position, id, |held| source.same_as(held.as_ref())).unwrap_or(source)
    }
}

/// One initializer's rows, in the order `finish_frozen_inventory` replayed them.
pub(super) struct InitializerLinkSource {
    /// Its local names: composition asks for them as strings (the content's suffix holds them, so `same_as` covers them).
    pub(super) local_names: Vec<String>,
    pub(super) owner: Option<(SymbolId, Arc<[u8]>)>,
    pub(super) contribution: Arc<initializer_contribution::FrozenInitializerContribution>,
    pub(super) debug: crate::debug_sources::FrozenDebugOrigins,
    pub(super) key: Key,
    /// The coverage part of `content`, kept to compare a request's initializer with this source without building it.
    pub(super) coverage: CoverageContent,
    pub(super) content: dm_link::EntryContent,
}
/// What an initializer's coverage writes into its link content: a marker, and for map and modified assignments the
/// count and the canonical body.
#[derive(PartialEq)]
pub(super) struct CoverageContent {
    marker: u8,
    assignments: Option<(u32, Arc<[u8]>)>,
}
impl CoverageContent {
    pub(super) fn of(coverage: &crate::initialization_artifact::InitializationCoverage) -> Self {
        use crate::initialization_artifact::InitializationCoverage;
        match coverage {
            InitializationCoverage::DeclarationWrites(_) | InitializationCoverage::DeclarationPresence(_) => {
                Self { marker: 0, assignments: None }
            }
            InitializationCoverage::MapAssignments { count, canonical_body } => {
                Self { marker: 1, assignments: Some((*count, Arc::clone(canonical_body))) }
            }
            InitializationCoverage::ModifiedAssignments { count, canonical_body } => {
                Self { marker: 2, assignments: Some((*count, Arc::clone(canonical_body))) }
            }
        }
    }
    pub(super) fn write(&self, content: &mut Vec<u8>) {
        content.push(self.marker);
        if let Some((count, body)) = &self.assignments {
            content.extend_from_slice(&count.to_le_bytes());
            content.extend_from_slice(&(body.len() as u64).to_le_bytes());
            content.extend_from_slice(body);
        }
    }
}
impl ContributorSource for InitializerLinkSource {
    fn rows(&self, rows: &mut LinkInventory) {
        if let Some(owner) = &self.owner {
            rows.spellings.push(owner.clone());
        }
        for payload in &self.contribution.strings {
            rows.spellings.push((payload.id, Arc::clone(&payload.bytes)));
            rows.entries.push(Entry {
                key: Key::String(payload.id),
                content: Arc::clone(&payload.bytes).into(),
            });
        }
        rows.slots.extend(self.contribution.slots.iter().copied());
        debug_rows(&self.debug, rows);
        rows.entries.push(Entry {
            key: self.key,
            content: self.content.clone(),
        });
        string_rows(self.local_names.iter().map(|name| Arc::from(name.as_bytes())), rows);
        variable_rows(self.key, self.local_names.iter().map(String::as_str), rows);
        procedure_list_rows(self.key, rows);
    }
    fn same_as(&self, previous: &dyn ContributorSource) -> bool {
        let Some(previous) = previous.as_any().downcast_ref::<Self>() else {
            return false;
        };
        Arc::ptr_eq(&self.contribution, &previous.contribution)
            && self.key == previous.key
            && self.owner == previous.owner
            && self.debug.same_paths(&previous.debug)
            && self.content == previous.content
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn stored_digest(&self) -> Option<u128> {
        Some(dm_link::session::rows_digest(self))
    }
}

fn detail_or_verify() -> bool {
    std::env::var_os("DMB_TIMINGS_DETAIL").is_some_and(|value| value == "1") || verify_enabled()
}
pub(super) fn verify_enabled() -> bool {
    std::env::var_os("DMB_LINK_VERIFY").is_some_and(|value| value == "1")
}

/// The full build: every contributor replayed after the base, the procedure and string orders completed, every key
/// numbered against `previous`.
fn full_build(
    mut inventory: LinkInventory,
    sources: &[Contributor],
    units: &[FrozenUnit],
    previous: Option<&dm_link::BindingTables>,
) -> Result<LinkTables, IntegrationError> {
    let replay = dm_profile::detail_timer("link.full.replay");
    for contributor in sources {
        contributor.source.rows(&mut inventory);
    }
    drop(replay);
    let procedure_timer = dm_profile::detail_timer("link.orders.procedures");
    procedure_order::complete(&mut inventory).map_err(IntegrationError::InvalidInitializer)?;
    drop(procedure_timer);
    let string_timer = dm_profile::detail_timer("link.orders.strings");
    string_order::complete(&mut inventory, units).map_err(IntegrationError::InvalidInitializer)?;
    drop(string_timer);
    let _detail = dm_profile::detail_timer("link.table_assignment");
    let _profile = dm_profile::stage("linking.table_assignment");
    LinkTables::build_with_bindings(inventory, previous).map_err(IntegrationError::Link)
}

/// Why this request cannot use the link session, if it cannot.
fn session_unsupported(base: &LinkInventory) -> Option<&'static str> {
    if !base.shared.is_empty() {
        return Some("base inventory replays shared contributions");
    }
    if base.append_orders.keys().any(|table| *table != Table::Procedure) {
        return Some("a fresh order other than the procedure roster");
    }
    if base.string_registration.is_some()
        && (base.orders.contains_key(&Table::String) || base.append_orders.contains_key(&Table::String))
    {
        return Some("source string registrations beside a supplied String order");
    }
    None
}

/// The full build with the retained previous bindings, outside the session.
fn retained_full(
    mut inventory: LinkInventory,
    sources: &[Contributor],
    units: &[FrozenUnit],
    bindings: &dm_link::RetainedBindings,
) -> Result<LinkTables, IntegrationError> {
    let replay = dm_profile::detail_timer("link.full.replay");
    for contributor in sources {
        contributor.source.rows(&mut inventory);
    }
    drop(replay);
    procedure_order::complete(&mut inventory).map_err(IntegrationError::InvalidInitializer)?;
    string_order::complete(&mut inventory, units).map_err(IntegrationError::InvalidInitializer)?;
    let _detail = dm_profile::detail_timer("link.table_assignment");
    bindings.build(inventory).map_err(IntegrationError::Link)
}

/// Number the request's keys: through the link session when the request has one, else the full build.
pub(super) fn link_tables(
    base: LinkInventory,
    sources: Vec<Contributor>,
    units: &[FrozenUnit],
    bindings: Option<&dm_link::RetainedBindings>,
    workers: usize,
) -> Result<LinkTables, IntegrationError> {
    let Some(bindings) = bindings else {
        return full_build(base, &sources, units, None);
    };
    if let Some(reason) = session_unsupported(&base) {
        dm_profile::detail_note(format_args!("detail link delta declined: {reason}"));
        return retained_full(base, &sources, units, bindings);
    }
    let lead_timer = dm_profile::detail_timer("link.session.leads");
    let fixed: HashSet<Key> = base.fixed.iter().map(|(key, _)| *key).collect();
    let mut lead_orders = std::collections::BTreeMap::new();
    if let Some(roster) = base.append_orders.get(&Table::Procedure) {
        lead_orders.insert(Table::Procedure, roster.clone());
    }
    let string_lead = match &base.string_registration {
        Some(registration) => Some(string_order::session_lead(registration, &fixed, units)),
        None => None,
    };
    drop(lead_timer);
    let base = Arc::new(base);
    match string_lead {
        Some(Ok(lead)) => {
            lead_orders.insert(Table::String, lead);
        }
        Some(Err(error)) => {
            // Invalid registrations: the full build reports them in its own order.
            dm_profile::detail_note(format_args!("detail link delta declined: {error}"));
            return retained_full((*base).clone(), &sources, units, bindings);
        }
        None => {}
    }
    let sections = base.section_ranges();
    let section_names: Vec<&'static str> = sections.iter().map(|(name, ..)| *name).collect();
    let mut contributors = Vec::with_capacity(sources.len() + sections.len());
    for (index, (_, entries, spellings, slots)) in sections.into_iter().enumerate() {
        contributors.push(Contributor {
            id: ContributorId::Base(BASE_SECTION_IDS + index as u32),
            source: Arc::new(BaseLinkSource {
                inventory: Arc::clone(&base),
                entries,
                spellings,
                slots,
            }),
        });
    }
    let base_sections = contributors.len();
    contributors.extend(sources);
    let input = SessionInput {
        contributors,
        fixed: base.fixed.clone(),
        orders: base.orders.clone(),
        lead_orders,
        reserved_prefixes: base.reserved_prefixes.clone(),
        strip_debug_ops: base.strip_debug_ops,
        workers,
    };
    let full = |previous: Option<&dm_link::BindingTables>| {
        full_build((*base).clone(), &input.contributors[base_sections..], units, previous)
    };
    let session_timer = dm_profile::detail_timer("link.table_assignment");
    let (tables, path, previous) = bindings.build_session(&input, full)?;
    drop(session_timer);
    if detail_or_verify() {
        match (&path, tables.delta()) {
            (dm_link::LinkPath::Full(reason), _) => {
                crate::daemon_eprintln!("native link: full build ({reason})")
            }
            (path, Some(delta)) => crate::daemon_eprintln!(
                "native link: {} (contributors {} clean, {} dirty{}, {} removed; keys {} added, {} removed, {} moved{}, {} content changed{})",
                match path {
                    dm_link::LinkPath::Delta => "delta".to_string(),
                    dm_link::LinkPath::Rebuild(reason) => format!("rebuild: {reason}"),
                    dm_link::LinkPath::Full(_) => unreachable!(),
                },
                delta.clean,
                delta.dirty.len(),
                dirty_by_kind(&delta.dirty, &section_names),
                delta.removed_contributors.len(),
                delta.added.len(),
                delta.removed.len(),
                delta.moved.len(),
                moved_by_table(&delta.moved),
                delta.content_changed.len(),
                if delta.same_bindings() { "; previous bindings kept" } else { "" },
            ),
            (_, None) => {}
        }
    }
    if verify_enabled() && !matches!(path, dm_link::LinkPath::Full(_)) {
        let _timer = dm_profile::detail_timer("link.verify");
        match full(previous.as_ref()) {
            Ok(reference) => {
                let mismatches = dm_link::session::compare(&tables, &reference, 50);
                for line in &mismatches {
                    crate::daemon_eprintln!("native link delta mismatch: {line}");
                }
                crate::daemon_eprintln!(
                    "native link verify: {} mismatches ({} keys)",
                    mismatches.len(),
                    reference.len()
                );
                // Every numbered string is some current contributor's row (incremental_core.md 11, E1).
                if let Some(orphans) = bindings.orphan_strings() {
                    for key in orphans.iter().take(20) {
                        crate::daemon_eprintln!("native link delta mismatch: string row without a contributor {key:?}");
                    }
                    crate::daemon_eprintln!("native link verify: {} orphan string rows", orphans.len());
                }
            }
            Err(error) => crate::daemon_eprintln!(
                "native link delta mismatch: the full build fails where the delta succeeded: {error:?}"
            ),
        }
    }
    Ok(tables)
}

/// ` [Type 12, Variable 3]`: how many moved keys each table holds, for the summary line (empty when none moved).
fn moved_by_table(moved: &[(dm_link::Key, u32, u32)]) -> String {
    if moved.is_empty() {
        return String::new();
    }
    let mut counts: Vec<(dm_link::Table, usize)> = Vec::new();
    for (key, _, _) in moved {
        match counts.iter_mut().find(|(table, _)| *table == key.table()) {
            Some((_, count)) => *count += 1,
            None => counts.push((key.table(), 1)),
        }
    }
    let parts: Vec<String> = counts.iter().map(|(table, count)| format!("{table:?} {count}")).collect();
    format!(" [{}]", parts.join(", "))
}

/// ` [Initializer 1245, base 1]`: the dirty contributors by kind (the key's variant, or the base inventory), for the summary line.
fn dirty_by_kind(dirty: &[dm_link::session::ContributorId], sections: &[&'static str]) -> String {
    if dirty.is_empty() {
        return String::new();
    }
    let mut counts: Vec<(String, usize)> = Vec::new();
    for id in dirty {
        let kind = match id {
            // A base section by its producer (`base/classes`); the composition string lists stay `base`.
            dm_link::session::ContributorId::Base(id) => match id
                .checked_sub(BASE_SECTION_IDS)
                .and_then(|index| sections.get(index as usize))
            {
                Some(name) => format!("base/{name}"),
                None => "base".to_string(),
            },
            // An initializer by its identity kind (`Initializer/Map`), so a kind that is rebuilt every request shows.
            dm_link::session::ContributorId::Keyed(Key::Initializer(identity)) => match identity {
                dm_link::InitializerIdentity::Global => "Initializer/Global",
                dm_link::InitializerIdentity::Class(_) => "Initializer/Class",
                dm_link::InitializerIdentity::Map { .. } => "Initializer/Map",
                dm_link::InitializerIdentity::Modified(_) => "Initializer/Modified",
            }
            .to_string(),
            dm_link::session::ContributorId::Keyed(key) => {
                let text = format!("{key:?}");
                text.split(['(', ' ', '{']).next().unwrap_or_default().to_string()
            }
        };
        match counts.iter_mut().find(|(name, _)| *name == kind) {
            Some((_, count)) => *count += 1,
            None => counts.push((kind, 1)),
        }
    }
    let parts: Vec<String> = counts.iter().map(|(kind, count)| format!("{kind} {count}")).collect();
    format!(" [{}]", parts.join(", "))
}
