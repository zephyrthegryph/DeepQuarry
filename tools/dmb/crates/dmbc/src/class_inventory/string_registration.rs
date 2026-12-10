//! One current registration stream from the existing declaration allocation ledger.
use dm_ir::SymbolId;
use dm_link::{
    Entry, Key, LinkInventory, StringRegistration, StringRegistrationEvent as Event,
    StringRegistrationSource,
};
use dm_tree::{allocation_ledger::AllocationKind, frontend::ColdFrontend};
use std::{collections::HashSet, sync::Arc};
mod callable;

/// The last request's field initializer scans: the candidate literals of each initializer text (`xxh3_128` of the text),
/// valid for one set of candidate names (`names_key`). A scan is a function of the text and the names only, so a body
/// edit, which moves the initializers' positions but none of their texts, scans nothing (the whole scan lexes every
/// initializer in the program). `DMB_SOURCE_STRINGS_VERIFY=1` scans every text as well and counts differences.
/// The map is carried as it is (texts scanned anew are added) while it holds at most twice the texts the last request
/// read; past that it is rebuilt from the texts the next request reads.
static LAST_SCANS: std::sync::Mutex<Option<LastScans>> = std::sync::Mutex::new(None);
struct LastScans {
    names: u128,
    scans: std::collections::HashMap<u128, Arc<[SymbolId]>>,
    /// Initializer texts the request that left the map read.
    read: usize,
}

/// Whether `strings` must be entered for `key`: absent, or (under verify) a fresh scan that differs from the held one.
fn differing_now(scans: &std::collections::HashMap<u128, Arc<[SymbolId]>>, key: u128, strings: &Arc<[SymbolId]>) -> bool {
    scans.get(&key).is_none_or(|held| !Arc::ptr_eq(held, strings))
}

fn verify_scans() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_SOURCE_STRINGS_VERIFY").is_some_and(|value| value == "1"))
}

pub(crate) fn contribute_source_strings(
    frontend: &ColdFrontend,
    bodies: &dm_tree::frontend::BodyArena<'_>,
    inventory: &mut LinkInventory,
) -> Result<(), String> {
    if inventory.string_registration.is_some() {
        return Err("source string registrations supplied twice".into());
    }
    let names: HashSet<_> = frontend
        .allocation_ledger
        .events
        .iter()
        .filter_map(|event| match event.kind {
            AllocationKind::Field { name, .. } => Some(name),
            _ => None,
        })
        .collect();
    let names_key = {
        let mut sorted: Vec<SymbolId> = names.iter().copied().collect();
        sorted.sort_unstable();
        let mut key = xxhash_rust::xxh3::Xxh3::new();
        key.update(b"dm-source-string-names-v1\0");
        for name in &sorted {
            key.update(&name.bits().to_le_bytes());
        }
        key.digest128()
    };
    let carried = LAST_SCANS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take()
        .filter(|last| last.names == names_key);
    // The held map is taken whole unless it outgrew the texts read (then only the texts this request reads are kept).
    let (mut scans, previous_scans) = match carried {
        Some(last) if last.scans.len() <= 2 * last.read + 4096 => (last.scans, Default::default()),
        Some(last) => (std::collections::HashMap::with_capacity(last.read), last.scans),
        None => Default::default(),
    };
    let (mut reused, mut scanned, mut differing) = (0usize, 0usize, 0usize);
    let verify = verify_scans();
    let names_timer = dm_profile::detail_timer("source_strings.existing");
    let mut existing: HashSet<_> = inventory
        .entry_iter()
        .filter_map(|entry| match entry.key {
            Key::String(id) => Some(id),
            _ => None,
        })
        .collect();
    let symbols = frontend.snapshot.tree.symbols();
    for &name in &names {
        let text = symbols.text(name).ok_or("source field spelling absent")?;
        // Keep collision validation in the ordinary numeric linker.
        if SymbolId::of(text) != name {
            return Err("source field spelling differs from symbolic identity".into());
        }
        let bytes: Arc<[u8]> = Arc::from(text.as_bytes());
        inventory.spellings.push((name, Arc::clone(&bytes)));
        if existing.insert(name) {
            inventory.entries.push(Entry {
                key: Key::String(name),
                content: bytes.into(),
            });
        }
    }
    drop(names_timer);
    let events_timer = dm_profile::detail_timer("source_strings.events");
    let mut registration = StringRegistration::default();
    let mut first_root = false;
    for event in frontend.allocation_ledger.events.iter() {
        let source = StringRegistrationSource {
            encounter_order: event.encounter_order,
            expanded_start: event.span.start,
            expanded_end: event.span.end,
        };
        match event.kind {
            AllocationKind::Field {
                owner,
                name,
                initializer,
                ..
            } => {
                registration.events.push(Event::FieldName {
                    owner,
                    name,
                    source,
                });
                if let Some(span) = initializer {
                    let text = frontend.expanded.text.get(span.range()).ok_or(
                        "field initializer string registration lies outside current source",
                    )?;
                    let text_key = xxhash_rust::xxh3::xxh3_128(text.as_bytes());
                    let previous: &std::collections::HashMap<u128, Arc<[SymbolId]>> = &previous_scans;
                    let strings = match scans.get(&text_key).or_else(|| previous.get(&text_key)) {
                        Some(held) => {
                            reused += 1;
                            match verify.then(|| candidate_literals(text, &names)).transpose()? {
                                Some(fresh) if held[..] != fresh[..] => {
                                    differing += 1;
                                    Arc::from(fresh)
                                }
                                _ => Arc::clone(held),
                            }
                        }
                        None => {
                            scanned += 1;
                            Arc::from(candidate_literals(text, &names)?)
                        }
                    };
                    if differing_now(&scans, text_key, &strings) {
                        scans.insert(text_key, Arc::clone(&strings));
                    }
                    if !strings.is_empty() {
                        registration.events.push(Event::DeclarationStrings {
                            owner,
                            name,
                            strings,
                            source,
                        });
                    }
                }
            }
            AllocationKind::Procedure {
                owner,
                name,
                verb: false,
                body,
                ..
            } if owner == SymbolId::of("/") && !first_root => {
                first_root = true;
                let occurrence = frontend
                    .bodies
                    .iter()
                    .find(|occurrence| occurrence.expanded_span == body)
                    .ok_or("first root callable allocation has no current source occurrence")?;
                let input = frontend
                    .body_input(occurrence)
                    .map_err(|error| error.message)?;
                let identity = crate::lowering::source_unit_identity(frontend, occurrence)?;
                if identity.identity.owner != owner
                    || identity.identity.name != name
                    || identity.identity.namespace != crate::lowering::Namespace::Proc
                {
                    return Err(
                        "first root callable allocation differs from current callable identity"
                            .into(),
                    );
                }
                registration.events.push(Event::FirstRootCallable {
                    callable: crate::symbolic::unit_key(identity.identity),
                    declaration: occurrence.declaration.0,
                    strings: {
                        // A demand may borrow a previously parsed owner; the
                        // BodyArena's separate profile counts actual parses.
                        let _profile =
                            dm_profile::item("string_registration.first_root_body_demand");
                        bodies
                            .with_parsed(occurrence, |parsed| {
                                callable::registrations(frontend, &input, parsed, &names)
                            })
                            .map_err(|error| error.message)??
                            .into()
                    },
                    source,
                });
            }
            _ => {}
        }
    }
    drop(events_timer);
    if dm_profile::detail_enabled() || verify {
        crate::daemon_eprintln!(
            "native source strings: {reused} initializer scans reused, {scanned} scanned{}",
            if verify { format!(" (verify: {differing} differ)") } else { String::new() }
        );
    }
    *LAST_SCANS.lock().unwrap_or_else(|error| error.into_inner()) =
        Some(LastScans { names: names_key, scans, read: reused + scanned });
    inventory.string_registration = Some(registration);
    Ok(())
}

/// Stream existing lexical spans, retaining only candidate field spellings.
/// Unreachable/folded constant literals still register; other callable bodies
/// are never read. Nested interpolation literals use the same parsed expression
/// visitor and cooked decoder as emission, without evaluating any branches.
fn candidate_literals(text: &str, names: &HashSet<SymbolId>) -> Result<Vec<SymbolId>, String> {
    let mut seen = HashSet::new();
    Ok(candidate_literals_at(text, names, 0)?
        .into_iter()
        .filter_map(|(_, id)| seen.insert(id).then_some(id))
        .collect())
}

fn candidate_literals_at(
    text: &str,
    names: &HashSet<SymbolId>,
    base: usize,
) -> Result<Vec<(usize, SymbolId)>, String> {
    let mut strings = Vec::new();
    let mut error = None;
    let diagnostics = dm_syntax::visit_tokens(text, |token| {
        if token.kind != dm_syntax::TokenKind::String || error.is_some() {
            return;
        }
        if let Err(reason) =
            dm_codegen_byond::visit_constant_string_literals(token.text(text), |bytes| {
                let id = SymbolId::of_bytes(bytes);
                if names.contains(&id) {
                    match base.checked_add(token.span.start) {
                        Some(at) => strings.push((at, id)),
                        None => {
                            error = Some("string registration source coordinate overflow".into())
                        }
                    }
                }
            })
        {
            error = Some(reason);
        }
    });
    if let Some(error) = error {
        return Err(format!("source string registration: {error}"));
    }
    if let Some(error) = diagnostics.first() {
        return Err(format!("source string registration: {}", error.message));
    }
    Ok(strings)
}

#[cfg(test)]
mod tests;
