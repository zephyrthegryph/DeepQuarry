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
}

/// The base inventory as one contributor. A new base every request: it is diffed row by row.
pub(super) struct BaseLinkSource {
    pub(super) inventory: Arc<LinkInventory>,
}
impl ContributorSource for BaseLinkSource {
    fn rows(&self, rows: &mut LinkInventory) {
        rows.entries.extend(self.inventory.entry_iter());
        rows.spellings.extend(
            self.inventory
                .spelling_iter()
                .map(|(id, bytes)| (id, Arc::clone(bytes))),
        );
        rows.slots.extend(self.inventory.slot_iter().copied());
    }
    fn same_as(&self, previous: &dyn ContributorSource) -> bool {
        previous
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|previous| Arc::ptr_eq(&previous.inventory, &self.inventory))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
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
    pub(super) content: dm_link::EntryContent,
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
    let mut contributors = Vec::with_capacity(sources.len() + 1);
    contributors.push(Contributor {
        id: ContributorId::Base(0),
        source: Arc::new(BaseLinkSource {
            inventory: Arc::clone(&base),
        }),
    });
    contributors.extend(sources);
    let input = SessionInput {
        contributors,
        fixed: base.fixed.clone(),
        orders: base.orders.clone(),
        lead_orders,
        reserved_prefixes: base.reserved_prefixes.clone(),
        strip_debug_ops: base.strip_debug_ops,
    };
    let full = |previous: Option<&dm_link::BindingTables>| {
        full_build((*base).clone(), &input.contributors[1..], units, previous)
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
                dirty_by_kind(&delta.dirty),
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
fn dirty_by_kind(dirty: &[dm_link::session::ContributorId]) -> String {
    if dirty.is_empty() {
        return String::new();
    }
    let mut counts: Vec<(String, usize)> = Vec::new();
    for id in dirty {
        let kind = match id {
            dm_link::session::ContributorId::Base(_) => "base".to_string(),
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
