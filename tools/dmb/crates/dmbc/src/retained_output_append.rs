//! Appended callables and vars on the general path (`crate::retained_output`; doc/incremental_core.md,
//! "Plan for the remaining patches", step 4).
//!
//! When the frontend's change-set splice proves that an edit only added procs, verbs or plain vars to
//! existing types, relative to exactly the retained output's tree, `admit` takes the request instead of
//! composing the whole program: the new procedures are lowered with the changed bodies and appended to the
//! retained composed model with fresh indices (procedure, code list, frame variables, strings), existing
//! bodies that moved, changed or mention an appended name are relinked like any changed body, and each
//! owner's proc/verb list is rebuilt in fresh-build order. New procedures take the next free table index and
//! no existing index moves (no whole-model remap); the global procedure table order therefore differs from a
//! fresh build, and so does the string-id order of a new var's name. `dmb-equiv` gates both orders
//! (`typesof(/T/proc)` follows the procedure table, `vars` iterates name string ids), so a new proc or var is
//! listed last there instead of at its fresh position; the 2026-10-14 decision (order is not semantic)
//! accepts that, and the six-session tests allow exactly those moved names. Class proc/verb and
//! declaring-variable lists keep fresh order.
//!
//! The answers are not compared: an appended name changes only the answers that name it, and every text that
//! names it is a relowered body or the member's own declaration (a mention anywhere else declines).
//!
//! Declines (whole program) when: a name is a header callback or appears outside its own declaration and
//! bodies; a new unit has warnings, helpers, modified instances, required types, shared slots or
//! header-affecting bytecode features; a link key outside the String and Procedure tables would be added; a
//! shifted line falls where the insertion point is ambiguous; the retained model no longer describes the
//! retained image; or the owner's list cannot be reproduced.
use super::*;
use crate::composition::{PatchImage, PatchLink};
use std::collections::BTreeMap;
use crate::lowering::Namespace;
use dm_ir::SymbolId;

/// Old-to-new line mapping per file from aligned body starts and inserted
/// bodies. `None` where an inserted body lies between the neighbours.
struct InsertionLines {
    /// Per file, (old start, new start) of aligned bodies, sorted by old start.
    aligned: HashMap<Arc<str>, Vec<(usize, usize)>>,
    /// Per file, new start lines of inserted bodies, sorted.
    inserted: HashMap<Arc<str>, Vec<usize>>,
}
impl InsertionLines {
    fn map(&self, path: &str, line: usize) -> Option<usize> {
        let pairs = self.aligned.get(path).map(Vec::as_slice).unwrap_or_default();
        let inserted = self.inserted.get(path).map(Vec::as_slice).unwrap_or_default();
        let after = pairs.partition_point(|(old, _)| *old <= line);
        let previous = after.checked_sub(1).map(|index| pairs[index]);
        let next = pairs.get(after).copied();
        let delta = |(old, new): (usize, usize)| new as isize - old as isize;
        let between = |low: usize, high: usize| inserted.iter().any(|&at| at >= low && at <= high);
        let shifted = match (previous, next) {
            (Some(p), Some(n)) => {
                if delta(p) != delta(n) || between(p.1, n.1) {
                    return None;
                }
                delta(p)
            }
            (Some(p), None) => {
                if inserted.iter().any(|&at| at >= p.1) {
                    return None;
                }
                delta(p)
            }
            (None, Some(n)) => {
                if inserted.iter().any(|&at| at <= n.1) {
                    return None;
                }
                delta(n)
            }
            (None, None) => {
                if !inserted.is_empty() {
                    return None;
                }
                0
            }
        };
        usize::try_from(line as isize + shifted).ok()
    }
}

/// The procedure table a fresh build of `frontend` assigns, as `map[old] = new` over the patched table (the retained
/// procedures, then `appended` at the next free indexes): fresh named-procedure order is the declared callables in
/// emission order, then the overrides in emission order (`class_inventory`, `MethodRoster`), and generated helpers and
/// initializers follow them. Each appended procedure goes right after the nearest earlier retained procedure in that
/// order; the retained ones keep their relative order, which is checked against the fresh order (a mismatch declines).
/// None when nothing moves. A reserved index (0xffff) keeps its placeholder.
pub(super) fn fresh_procedure_map(
    frontend: &dm_tree::frontend::ColdFrontend,
    tables: &dm_link::LinkTables,
    appended: &[u32],
) -> Result<Option<Vec<u32>>, String> {
    let Some(&first_new) = appended.iter().min() else {
        return Ok(None);
    };
    let total = appended.iter().max().map_or(0, |last| *last as usize + 1);
    let reserved = |index: usize| dm_link::is_reserved_table_index(dm_link::Table::Procedure, index as u32);
    let span = (first_new as usize..total).filter(|index| !reserved(*index)).count();
    if appended.len() != span {
        return Err("appended procedures are not the end of the procedure table".into());
    }
    let new: std::collections::BTreeSet<u32> = appended.iter().copied().collect();
    let fresh = fresh_source_procedures(frontend, tables)?;
    if new.iter().any(|index| !fresh.contains(index)) {
        return Err("an appended procedure is not a source callable".into());
    }
    // Each appended procedure follows the nearest earlier retained one in fresh order.
    let mut after: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut before_all = Vec::new();
    let mut previous: Option<u32> = None;
    for &index in &fresh {
        if new.contains(&index) {
            match previous {
                Some(old) => after.entry(old).or_default().push(index),
                None => before_all.push(index),
            }
        } else {
            if previous.is_some_and(|old| old >= index) {
                return Err("retained procedures are not in fresh named-procedure order".into());
            }
            previous = Some(index);
        }
    }
    let first_source = fresh.iter().copied().filter(|index| !new.contains(index)).min();
    let mut order = Vec::with_capacity(total);
    for old in 0..first_new {
        if reserved(old as usize) {
            continue;
        }
        if Some(old) == first_source {
            order.extend(before_all.iter().copied());
        }
        order.push(old);
        if let Some(moved) = after.get(&old) {
            order.extend(moved.iter().copied());
        }
    }
    if first_source.is_none() {
        order.extend(before_all.iter().copied());
    }
    let mut map = vec![u32::MAX; total];
    for (old, slot) in map.iter_mut().enumerate() {
        if reserved(old) {
            *slot = old as u32;
        }
    }
    let mut next = 0usize;
    for old in order {
        while reserved(next) {
            next += 1;
        }
        map[old as usize] = next as u32;
        next += 1;
    }
    if next > total || map.iter().any(|&new| new == u32::MAX) {
        return Err("appended procedure placement is incomplete".into());
    }
    if map.iter().enumerate().all(|(old, &new)| old as u32 == new) {
        return Ok(None);
    }
    Ok(Some(map))
}

/// The current indexes of the source callables `tables` holds, in fresh named-procedure order: declared callables in
/// emission order, then overrides in emission order, keyed as `class_projection::member_contribution` keys them.
fn fresh_source_procedures(
    frontend: &dm_tree::frontend::ColdFrontend,
    tables: &dm_link::LinkTables,
) -> Result<Vec<u32>, String> {
    let tree = &frontend.snapshot.tree;
    let mut declared = Vec::new();
    let mut overrides = Vec::new();
    for &id in frontend.emission_order.iter() {
        let Some(occurrence) = frontend.snapshot.occurrences.get(id) else {
            return Err("emission order names an unknown occurrence".into());
        };
        let dm_tree::Target::Member(member_id) = occurrence.target else {
            continue;
        };
        let Some(member) = tree.member(member_id) else {
            return Err("emission order names an unknown member".into());
        };
        let verb = match member.kind {
            dm_tree::MemberKind::Proc => false,
            dm_tree::MemberKind::Verb => true,
            _ => continue,
        };
        let owner = tree.type_node(member.owner).ok_or("callable owner has no type")?.path;
        let depth = tree
            .override_chain(member_id)
            .iter()
            .filter(|id| {
                tree.member(**id).is_some_and(|previous| {
                    previous.owner == member.owner && previous.kind == member.kind && previous.name == member.name
                })
            })
            .count()
            .checked_sub(1)
            .ok_or("callable is missing from its own override chain")?;
        let occurrence = u32::try_from(depth).map_err(|_| "procedure occurrence overflow")?;
        let key = if verb {
            dm_link::Key::Verb { owner, name: member.name, occurrence }
        } else {
            dm_link::Key::Proc { owner, name: member.name, occurrence }
        };
        if member.definition == dm_tree::DefinitionMode::Declare {
            declared.push(key);
        } else {
            overrides.push(key);
        }
    }
    Ok(declared.into_iter().chain(overrides).filter_map(|key| tables.index(key)).collect())
}

fn mention_offsets(text: &[u8], name: &[u8]) -> Vec<usize> {
    memchr::memmem::find_iter(text, name)
        .filter(|&at| word_at(text, at, name))
        .collect()
}
/// Index of the body whose expanded text contains `at`, if any (bodies are in expanded order).
fn body_at(bodies: &[dm_tree::frontend::BodyOccurrence], at: usize) -> Option<usize> {
    let after = bodies.partition_point(|body| body.expanded_span.start as usize <= at);
    let index = after.checked_sub(1)?;
    (at < bodies[index].expanded_span.end as usize).then_some(index)
}

/// What `admit` proved about an appended-callable edit: the current bodies that are new, the aligned
/// bodies to relower, and how lines moved.
pub(crate) struct AppendAdmission {
    /// Current indices of aligned bodies whose text or position changed or that mention an appended name.
    changed: Vec<usize>,
    /// Current indices of the appended bodies.
    inserted: Vec<usize>,
    /// Current index of an aligned body -> its index in the retained roster.
    base_index: HashMap<usize, usize>,
    lines: InsertionLines,
}
impl AppendAdmission {
    /// The bodies to lower: changed aligned ones, then the appended ones.
    pub(super) fn selected(&self) -> Vec<usize> {
        self.changed.iter().chain(&self.inserted).copied().collect()
    }
}

/// Admit an edit that only appended callables or plain vars relative to the retained output's own tree.
pub(super) fn admit_appended(
    frontend: &dm_tree::frontend::ColdFrontend,
    shape: &SourceShape,
    base: &OutputBase,
    appended: &dm_tree::AppendedCallables,
) -> Result<AppendAdmission, String> {
    let tree = &frontend.snapshot.tree;
    if appended.from_identity != base.shape.tree_identity {
        return Err("appended callables are not relative to the retained output".into());
    }
    dm_profile::request_mark("append.inputs_compared");
    let symbols = tree.symbols();
    let text = frontend.expanded.text.as_str().as_bytes();
    let mut appended_names = std::collections::HashMap::<SymbolId, usize>::new();
    for &(_, name, _) in &appended.members {
        *appended_names.entry(name).or_default() += 1;
    }
    for field in &appended.fields {
        *appended_names.entry(field.name).or_default() += 1;
    }
    dm_profile::request_mark("append.names_checked");
    // Split current bodies into aligned (existing) and inserted (appended).
    let is_appended = |body: &dm_tree::frontend::BodyOccurrence| -> bool {
        tree.member(body.member).is_some_and(|member| {
            let owner = tree.type_node(member.owner).map(|node| node.path);
            appended
                .members
                .iter()
                .any(|&(o, n, k)| Some(o) == owner && n == member.name && k == member.kind)
        })
    };
    let mut aligned = Vec::with_capacity(base.shape.bodies.len());
    let mut inserted = Vec::new();
    for (index, body) in frontend.bodies.iter().enumerate() {
        if is_appended(body) {
            inserted.push(index);
        } else {
            aligned.push(index);
        }
    }
    if aligned.len() != base.shape.bodies.len() || inserted.len() != appended.members.len() {
        return Err("appended bodies do not align with the patch base".into());
    }
    // Bodies that mention an appended name are relowered: their lowering may now resolve the name to
    // the new member. A mention outside every body (a var default, an initializer) declines.
    let ordered_bodies = frontend
        .bodies
        .windows(2)
        .all(|pair| pair[0].expanded_span.end <= pair[1].expanded_span.start);
    let mut mentioning = std::collections::BTreeSet::new();
    for (&name, &count) in &appended_names {
        let spelling = symbols.text(name).ok_or("appended name has no spelling")?;
        if crate::class_projection::recognizes_callback(name) || spelling.starts_with("Mouse") {
            return Err("appended callable is a header callback".into());
        }
        // Each declaration header names it once; any other mention outside a body could be a
        // reference whose meaning depends on the new member.
        let mut outside = 0usize;
        for at in mention_offsets(text, spelling.as_bytes()) {
            // A body span includes its declaration header: a mention inside an appended body (its
            // own header) counts with the declarations, a mention inside an existing body relowers it.
            match ordered_bodies.then(|| body_at(&frontend.bodies, at)).flatten() {
                Some(index) if !inserted.contains(&index) => {
                    mentioning.insert(index);
                }
                // A new body naming another appended member is lowered anyway; only the member's
                // own declaration counts against the declaration total.
                Some(index)
                    if tree
                        .member(frontend.bodies[index].member)
                        .is_some_and(|member| member.name != name) => {}
                _ => outside += 1,
            }
        }
        if outside != count {
            return Err(format!("{spelling} is referenced outside its declaration and bodies"));
        }
    }
    let mut lines = InsertionLines {
        aligned: HashMap::new(),
        inserted: HashMap::new(),
    };
    for (old, &index) in base.shape.bodies.iter().zip(&aligned) {
        let new = &shape.bodies[index];
        if old.path != new.path {
            return Err("aligned body moved to another file".into());
        }
        lines
            .aligned
            .entry(Arc::clone(&old.path))
            .or_default()
            .push((old.line, new.line));
    }
    for pairs in lines.aligned.values_mut() {
        pairs.sort_unstable();
    }
    for &index in &inserted {
        let new = &shape.bodies[index];
        lines
            .inserted
            .entry(Arc::clone(&new.path))
            .or_default()
            .push(new.line);
    }
    // Each added var shifts every later line of its file like an inserted body.
    if !appended.fields.is_empty() {
        let mapping = frontend
            .source_export_mapping()
            .ok_or("source mapping unavailable for an added var")?;
        for field in &appended.fields {
            let id = tree
                .lookup_type(field.owner)
                .and_then(|owner| tree.resolve(owner, field.name, dm_tree::MemberKind::Var))
                .ok_or("added var is not resolvable")?;
            let occurrences = frontend.snapshot.occurrences.for_target(dm_tree::Target::Member(id));
            let [occurrence] = occurrences else {
                return Err("added var has no unique declaration occurrence".into());
            };
            let location = mapping
                .location_of(*occurrence)
                .ok_or("added var has no source location")?;
            lines
                .inserted
                .entry(Arc::clone(&location.semantic_path))
                .or_default()
                .push(location.line);
        }
        for starts in lines.inserted.values_mut() {
            starts.sort_unstable();
        }
    }
    let changed: Vec<usize> = aligned
        .iter()
        .zip(&base.shape.bodies)
        // Dense declaration/member IDs (part of the body digest) shift on
        // insertion; identity is owner/name/occurrence, so compare position
        // and text only. Unchanged bodies that mention an appended name are relowered too.
        .filter(|(&index, old)| {
            let new = &shape.bodies[index];
            new.text != old.text
                || new.line != old.line
                || new.path != old.path
                || mentioning.contains(&index)
        })
        .map(|(&index, _)| index)
        .collect();
    let base_index: HashMap<usize, usize> =
        aligned.iter().enumerate().map(|(old, &new)| (new, old)).collect();
    if changed.len() + inserted.len() > SPLICE_LIMIT {
        return Err("too many bodies to patch".into());
    }
    // The first root procedure registers its literals first, so its text must
    // be unchanged; moving it (a line shift) leaves the string order alone.
    if first_root_body(frontend).is_some_and(|root| {
        inserted.contains(&root)
            || changed
                .contains(&root)
                .then(|| base_index.get(&root).is_none_or(|&old| shape.bodies[root].text != base.shape.bodies[old].text))
                .unwrap_or(false)
    }) {
        return Err("first root procedure changed".into());
    }
    dm_profile::request_mark("append.admitted");
    Ok(AppendAdmission {
        changed,
        inserted,
        base_index,
        lines,
    })
}

/// Splice an admitted appended-callable edit into the retained output. `contributions` are the lowered
/// bodies of `AppendAdmission::selected`.
#[allow(clippy::too_many_arguments)]
pub(super) fn splice_appended(
    retained: RetainedOutput<'_>,
    admission: AppendAdmission,
    answered: Answered,
    base: &OutputBase,
    link: &PatchLink,
    image: &PatchImage,
    frontend: &dm_tree::frontend::ColdFrontend,
    contributions: Vec<crate::symbolic::PreparedContribution>,
    query: (
        Arc<crate::driver_facts::PreparedAbiUnits>,
        Arc<crate::startup::StartupFacts>,
    ),
    statics: super::statics::StaticPlan,
    executor: &dm_exec::BuildExecutor,
) -> Result<Patched, String> {
    let AppendAdmission {
        changed,
        inserted,
        base_index,
        lines,
    } = admission;
    let tree = &frontend.snapshot.tree;
    let appended = tree
        .appended_callables()
        .ok_or("not an appended-callable edit")?;
    let symbols = tree.symbols();
    let shape = retained.shape;
    let starts = retained
        .generation
        .model_table_starts(base.dmb_hash)
        .ok_or("retained model released or differs from the retained output")?;
    // Freeze new units on their own and extend the tables append-only.
    let mut existing = Vec::new();
    let mut fresh = Vec::new();
    let mut entries = Vec::new();
    for contribution in contributions {
        let record = contribution.patch_record();
        let identity = record.record.identity();
        if let Some(old) = base.units.get(&identity) {
            // An existing body may now reference appended members (new link keys, resolved through
            // the extended tables below) and own new literals (appended strings). Everything that
            // shapes its procedure record (frame, ABI, features, instances, helpers) must match.
            let (new_parts, old_parts) = (record.footprint(), old.footprint());
            for ((name, new), (_, old)) in new_parts.iter().zip(&old_parts) {
                if new != old && !matches!(*name, "strings" | "value_strings" | "inventory") {
                    return Err(format!("unit {identity:?} link footprint changed: {name}"));
                }
            }
            if new_parts.iter().zip(&old_parts).any(|((name, new), (_, old))| {
                new != old && matches!(*name, "strings" | "value_strings")
            }) {
                entries.extend(record.record.string_entries());
            }
            existing.push((contribution, record));
            continue;
        }
        if !contribution.current_warnings(symbols).map_err(|error| format!("{error}"))?.is_empty() {
            return Err("appended procedure has warnings".into());
        }
        let (unit, unit_entries) =
            crate::symbolic::freeze_appended(contribution, symbols)?;
        let features = unit.bytecode_features();
        if features.external || features.source_features != Default::default() {
            return Err("appended procedure has header-affecting bytecode features".into());
        }
        entries.extend(unit_entries);
        fresh.push((unit, record));
    }
    entries.extend(statics.entries());
    let (tables, added) = link
        .tables
        .extended(entries, &starts)
        .map_err(|error| format!("append link: {error:?}"))?;
    dm_profile::request_mark("append.tables_extended");
    let mut new_strings = Vec::new();
    for &(key, index) in &added {
        match key {
            dm_link::Key::String(_) => new_strings.push((
                index,
                tables.content(key).ok_or("appended string content")?.to_vec(),
            )),
            dm_link::Key::Proc { .. } | dm_link::Key::Verb { .. } | dm_link::Key::ProcedureStatic(_) => {}
            other => return Err(format!("append would add {other:?}")),
        }
    }
    // Existing changed bodies: same admission as body patches.
    let mut rows = Vec::new();
    let mut unit_warnings = BTreeMap::new();
    for (contribution, record) in &existing {
        let identity = record.record.identity();
        let old = &base.units[&identity];
        let source = contribution.current_source();
        let moved_only = changed.iter().any(|&index| {
            let body = &frontend.bodies[index];
            body.source.semantic_path == source.semantic_path
                && body.source.line == source.line
                && shape.bodies[index].text == base.shape.bodies[base_index[&index]].text
        });
        if (record.modified || old.modified()) && !moved_only {
            return Err(format!("unit {identity:?} has modified instances"));
        }
        let words = record
            .record
            .link_words(&tables, &link.mobs)
            .map_err(|error| format!("unit {identity:?} link: {error:?}"))?;
        let index = tables
            .index(crate::symbolic::unit_key(identity))
            .ok_or("existing unit has no procedure index")?;
        let code = *image
            .proc_code
            .get(index as usize)
            .ok_or("existing unit has no code row")?;
        if !record.record.helper_words(&tables, &link.mobs).map_err(|error| format!("{error:?}"))?.is_empty() {
            return Err(format!("unit {identity:?} has helpers"));
        }
        rows.push((code as usize, words));
        unit_warnings.insert(
            identity,
            contribution
                .current_warnings(symbols)
                .map_err(|error| format!("unit {identity:?} warnings: {error}"))?,
        );
    }
    // Initializers whose debug lines moved are relinked like body patches.
    let shift_failed = std::cell::Cell::new(false);
    let shift = |path: &str, line: u32| match lines.map(path, line as usize) {
        Some(line) => line as u32,
        None => {
            shift_failed.set(true);
            line
        }
    };
    let mut initializers = Vec::with_capacity(link.initializers.len());
    for code in &link.initializers {
        match code
            .relink_shifted(&tables, &link.mobs, &shift)
            .map_err(|error| format!("{:?} relink: {error:?}", code.key))?
        {
            Some((words, moved)) => {
                let index = tables.index(code.key).ok_or("initializer has no index")?;
                let row = *image
                    .proc_code
                    .get(index as usize)
                    .ok_or("initializer has no code row")?;
                rows.push((row as usize, words));
                initializers.push(moved);
            }
            None => initializers.push(code.clone()),
        }
    }
    if shift_failed.get() {
        return Err("a shifted initializer line lies at an ambiguous insertion point".into());
    }
    let mut warnings = (*base.warnings).clone();
    for warning in &mut warnings.prefix {
        if let Some(line) = warning.location.line.as_mut() {
            *line = lines
                .map(&warning.location.semantic_path, *line)
                .ok_or("a declaration warning lies at an ambiguous insertion point")?;
        }
    }
    for (identity, current) in &mut warnings.units {
        if let Some(rebound) = unit_warnings.remove(identity) {
            *current = rebound;
        }
    }
    let local = crate::local_warnings::capture(frontend)
        .map_err(|error| format!("local warnings: {error:?}"))?;
    let output_warnings = warnings.render(local);
    // Owner list order: fresh membership is undeclared callables in reverse
    // encounter order, then declared ones in reverse encounter order, then the
    // engine's own entries. The old list must be reproduced exactly without
    // the new entries, which validates the rule for this class.
    let mut per_owner: BTreeMap<(SymbolId, bool), Vec<(usize, bool, u32, bool)>> = BTreeMap::new();
    for (position, body) in frontend.bodies.iter().enumerate() {
        let Some(member) = tree.member(body.member) else {
            continue;
        };
        let Some(owner) = tree.type_node(member.owner).map(|node| node.path) else {
            continue;
        };
        if !appended.members.iter().any(|&(o, _, _)| o == owner) {
            continue;
        }
        let identity = crate::lowering::source_unit_identity(frontend, body)?.identity;
        let verb = identity.namespace == Namespace::Verb;
        if !appended.members.iter().any(|&(o, _, k)| {
            o == owner && (k == dm_tree::MemberKind::Verb) == verb
        }) {
            continue;
        }
        let index = tables
            .index(crate::symbolic::unit_key(identity))
            .ok_or("owner callable has no procedure index")?;
        per_owner.entry((owner, verb)).or_default().push((
            position,
            member.definition == dm_tree::DefinitionMode::Declare,
            index,
            inserted.contains(&position),
        ));
    }
    let mut list_updates = Vec::new();
    for ((owner, verb), members) in per_owner {
        let order = |include_new: bool| -> Vec<u32> {
            let mut undeclared: Vec<_> = members.iter().filter(|m| !m.1 && (include_new || !m.3)).collect();
            let mut declared: Vec<_> = members.iter().filter(|m| m.1 && (include_new || !m.3)).collect();
            undeclared.sort_by_key(|m| std::cmp::Reverse(m.0));
            declared.sort_by_key(|m| std::cmp::Reverse(m.0));
            undeclared.into_iter().chain(declared).map(|m| m.2).collect()
        };
        // Global procs belong to no class list: the root owns no class record.
        if owner == SymbolId::of("/") && tables.index(dm_link::Key::Type(owner)).is_none() {
            continue;
        }
        let class = tables
            .index(dm_link::Key::Type(owner))
            .ok_or("owner type has no class index")?;
        list_updates.push((class as usize, verb, order(false), order(true)));
    }
    // New procedure records in key order of their appended indexes.
    let mut procedures = Vec::new();
    for (unit, record) in fresh {
        let identity = record.record.identity();
        let index = tables
            .index(crate::symbolic::unit_key(identity))
            .ok_or("appended unit has no procedure index")?;
        let words = record
            .record
            .link_words(&tables, &link.mobs)
            .map_err(|error| format!("appended unit link: {error:?}"))?;
        let declared = appended.members.iter().any(|&(o, n, _)| o == identity.owner && n == identity.name)
            && tree
                .lookup_type(identity.owner)
                .and_then(|owner| {
                    let kind = if identity.namespace == Namespace::Verb {
                        dm_tree::MemberKind::Verb
                    } else {
                        dm_tree::MemberKind::Proc
                    };
                    tree.resolve(owner, identity.name, kind)
                })
                .and_then(|id| tree.member(id))
                .is_some_and(|member| member.definition == dm_tree::DefinitionMode::Declare);
        procedures.push((index, record, crate::composition::append::NewProcedure {
            unit,
            words,
            index,
            declared,
        }));
    }
    procedures.sort_by_key(|(index, _, _)| *index);
    // The appended procedures take the next free indexes; their fresh position is runtime-observable (typesof(/T/proc),
    // callHook), so the table is renumbered to fresh order once they are emitted (`fresh_procedure_map`).
    let appended_indexes: Vec<u32> = procedures.iter().map(|(index, _, _)| *index).collect();
    let proc_map = fresh_procedure_map(frontend, &tables, &appended_indexes)?;
    // Added plain vars: one Variables record and one pair in the owner's
    // declaring-variable list each. The pair goes where a fresh build puts it:
    // authored declaration order among the owner's declared vars.
    #[derive(Clone, Copy)]
    enum Declared {
        /// Variables-table record of a var the base already declared.
        Existing(u32),
        /// Index into `appended.fields`.
        Added(usize),
    }
    struct OwnerFields {
        class: usize,
        order: Vec<Declared>,
    }
    let mut owner_fields: Vec<OwnerFields> = Vec::new();
    {
        let mut owners: Vec<SymbolId> = Vec::new();
        for field in &appended.fields {
            if !owners.contains(&field.owner) {
                owners.push(field.owner);
            }
        }
        for owner in owners {
            let owner_id = tree.lookup_type(owner).ok_or("added var owner is unknown")?;
            let node = tree.type_node(owner_id).ok_or("added var owner has no node")?;
            let mut order = Vec::new();
            for &member_id in node.members.iter() {
                let member = tree.member(member_id).ok_or("owner member is unknown")?;
                if member.kind != dm_tree::MemberKind::Var
                    || member.definition != dm_tree::DefinitionMode::Declare
                {
                    continue;
                }
                match appended
                    .fields
                    .iter()
                    .position(|other| other.owner == owner && other.name == member.name)
                {
                    Some(index) => order.push(Declared::Added(index)),
                    None => order.push(Declared::Existing(
                        retained
                            .generation
                            .field_record(owner, member.name)
                            .ok_or("a declared var of the owner has no retained record")?,
                    )),
                }
            }
            let added = order.iter().filter(|entry| matches!(entry, Declared::Added(_))).count();
            if added != appended.fields.iter().filter(|field| field.owner == owner).count() {
                return Err("added vars are not all among their owner's declarations".into());
            }
            let class = tables
                .index(dm_link::Key::Type(owner))
                .ok_or("added var owner has no class index")?;
            owner_fields.push(OwnerFields { class: class as usize, order });
        }
    }
    let mut new_field_records: Vec<(SymbolId, SymbolId, u32)> = Vec::new();
    let mut units = (*base.units).clone();
    let mut new_procedures = Vec::new();
    for (_, record, procedure) in procedures {
        units.insert(record.record.identity(), crate::retained_output::UnitBase::of_record(&record));
        new_procedures.push(procedure);
    }
    let next = OutputBase {
        shape: Arc::clone(shape),
        units: Arc::new(units),
        inputs: Arc::new(retained.inputs),
        archive: retained.archive,
        resources: Arc::clone(&retained.resources.roster),
        warnings: Arc::new(warnings),
        answers: answered.version,
        answers_context: answered.context,
        marks: answered.marks,
        facts: answered.facts,
        restored: answered.restored,
        dmb_hash: 0,
    };
    dm_profile::request_mark("append.linked");
    let patched_rows = rows.len();
    let appended_count = new_procedures.len();
    let dmb = retained.generation.patch_model(
        base.dmb_hash,
        |model| crate::composition::append::append_table_strings(model, &new_strings),
        |model, strings| {
            // Static records first: the link tables number them from the model's record count.
            statics.apply(model, strings, &tables)?;
            for (row, words) in &rows {
                *model.lists.get_mut(*row).ok_or_else(|| {
                    crate::composition::CompositionError::NonContiguous("code row".into())
                })? = words.as_ref().clone();
            }
            crate::composition::append::emit_procedures(
                model,
                strings,
                &tables,
                symbols,
                new_procedures,
            )?;
            let mut records = Vec::with_capacity(appended.fields.len());
            for field in &appended.fields {
                let name = symbols.text(field.name).ok_or_else(|| {
                    crate::composition::CompositionError::NonContiguous("added var name has no spelling".into())
                })?;
                let name_id = strings.intern(model, name.as_bytes())?;
                let record = u32::try_from(model.variables.len()).map_err(|_| {
                    crate::composition::CompositionError::NonContiguous("variable table overflow".into())
                })?;
                let (kind, value) = match field.default {
                    dm_tree::DefaultLiteral::Null => (0u8, 0u32),
                    dm_tree::DefaultLiteral::Number(bits) => (42u8, bits),
                    dm_tree::DefaultLiteral::Text(literal) => {
                        let spelled = symbols.text(literal).ok_or_else(|| {
                            crate::composition::CompositionError::NonContiguous("added var default has no spelling".into())
                        })?;
                        let inner = spelled.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).ok_or_else(|| {
                            crate::composition::CompositionError::NonContiguous("added var default is not a string literal".into())
                        })?;
                        (6u8, strings.intern(model, inner.as_bytes())?)
                    }
                };
                model.variables.push(byond_dmb::dmb::Variable { kind, value, name: name_id });
                records.push(record);
                new_field_records.push((field.owner, field.name, record));
            }
            for plan in &owner_fields {
                let current = model.classes[plan.class].lists_and_procs[4];
                let old_words = if current == byond_dmb::ids::NONE {
                    Vec::new()
                } else {
                    model.lists.get(current as usize).cloned().ok_or_else(|| {
                        crate::composition::CompositionError::NonContiguous("declaring list row".into())
                    })?
                };
                let old_records: Vec<u32> = plan
                    .order
                    .iter()
                    .filter_map(|entry| match entry {
                        Declared::Existing(record) => Some(*record),
                        Declared::Added(_) => None,
                    })
                    .collect();
                let listed: Vec<u32> = old_words.chunks(2).map(|pair| pair[0]).collect();
                if old_words.len() % 2 != 0 || listed != old_records {
                    return Err(crate::composition::CompositionError::NonContiguous(
                        "owner declaring-variable list does not follow authored order".into(),
                    ));
                }
                let mut words = Vec::with_capacity(old_words.len() + 2 * appended.fields.len());
                let mut old_pairs = old_words.chunks(2);
                for entry in &plan.order {
                    match entry {
                        Declared::Existing(_) => {
                            words.extend_from_slice(old_pairs.next().expect("validated length"))
                        }
                        Declared::Added(index) => {
                            words.extend([records[*index], appended.fields[*index].flags])
                        }
                    }
                }
                let id = crate::composition::append_list(model, words)?;
                model.classes[plan.class].lists_and_procs[4] = id;
            }
            for (class, verb, old, new) in &list_updates {
                let slot = usize::from(!*verb);
                let current = model.classes[*class].lists_and_procs[slot];
                let words = model.lists.get(current as usize).cloned().unwrap_or_default();
                if words.len() < old.len() || words[..old.len()] != old[..] {
                    return Err(crate::composition::CompositionError::NonContiguous(
                        "owner callable list does not follow fresh membership order".into(),
                    ));
                }
                let mut replacement = new.clone();
                replacement.extend_from_slice(&words[old.len()..]);
                let id = crate::composition::append_list(model, replacement)?;
                model.classes[*class].lists_and_procs[slot] = id;
            }
            if let Some(map) = &proc_map {
                let _timer = dm_profile::detail_timer("append.remap_procedures");
                if map.len() != model.procs.len() {
                    return Err(crate::composition::CompositionError::NonContiguous(
                        "procedure map does not cover the patched procedure table".into(),
                    ));
                }
                model.remap_procedures(map).map_err(|error| {
                    crate::composition::CompositionError::NonContiguous(format!("procedure remap: {error}"))
                })?;
            }
            Ok(())
        },
        crate::composition::PatchLink {
            tables: match &proc_map {
                Some(map) => tables.renumbered(dm_link::Table::Procedure, map),
                None => tables.clone(),
            },
            mobs: link.mobs.clone(),
            initializers,
        },
        next,
        executor,
    )?;
    retained.generation.extend_field_records(&new_field_records);
    dm_profile::request_mark("append.model_encoded");
    crate::daemon_eprintln!(
        "native incremental output: {appended_count} procedures and {} vars appended, {patched_rows} rows relinked",
        appended.fields.len()
    );
    Ok(Patched {
        dmb,
        warnings: output_warnings,
        query,
        changed_bodies: changed.len() + appended_count + appended.fields.len(),
        shifted_initializers: 0,
        patched_rows,
    })
}
