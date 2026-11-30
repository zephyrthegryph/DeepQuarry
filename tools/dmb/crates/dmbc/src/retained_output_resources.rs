//! A resource file whose content changed (an icon, a sound), on the general incremental path.
//!
//! A resource is linked by its content key (`dm_link::Key::Resource`), and the resource table is numbered in key order, so
//! a changed file takes another key and another index, and every resource between its old and its new index moves by one.
//! Code holds indexes, not keys: no body needs relowering for a changed resource. The patch is a rename and a permutation:
//! - **Classification** (`classify`): the non-text inputs differ from the retained output's only in file contents, every
//!   changed file is an archived resource, and the alias roster (names, files, archive order) is the same. The contents then
//!   pair one to one (old key -> new key); two aliases that shared one content and now differ (or the reverse) change the
//!   number of resource rows, which no renumbering expresses. A changed map (`.dmm`), skin (`.dmf`) or any other included
//!   file declines with its own reason.
//! - **Answers** (`QueryDb::prove_facts_except`): the declarations and the answer world are the retained output's, so every
//!   answer they determine is equal; each resource search answers as it did, or with the renamed content of the same file.
//! - **Link** (`rename`): the patch link tables bind the new keys, the resource indexes take the fresh order of the new
//!   key set (the retained table must have had the fresh order of the old set), and a retained initializer that links a
//!   renamed resource declines (its symbolic code names the old key).
//! - **Image** (`apply`): `Dmb::remap_resources` moves every resource reference; the resource rows are the request's.
//!   The `.rsc` is the request's own archive. The output is byte-identical to a fresh compile.
use super::*;
use std::collections::BTreeSet;

/// Old content key -> new content key of every resource whose content changed.
pub(crate) type Renames = BTreeMap<u128, u128>;

/// The resource table of the patched output.
pub(crate) struct ResourceRename {
    /// Old resource index -> new, over the whole table.
    pub(crate) map: Vec<u32>,
    /// The patch link tables with the renamed keys and the new indexes.
    pub(crate) tables: dm_link::LinkTables,
}

fn extension(path: &std::path::Path) -> String {
    path.extension().map(|extension| extension.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// The resources whose content changed between the retained output and this request, `None` when no non-text input and
/// not the archive changed; `Err` names a difference that is not a resource content change.
pub(crate) fn classify(retained: &RetainedOutput<'_>, base: &OutputBase) -> Result<Option<Renames>, String> {
    let archive_changed = retained.archive != base.archive;
    let changed = retained
        .inputs
        .non_text_content_changes(&base.inputs, archive_changed)
        .map_err(|difference| format!("non-text input changed: {difference}"))?;
    if changed.is_empty() {
        return if archive_changed { Err("resource archive changed".into()) } else { Ok(None) };
    }
    let current = &retained.resources.roster;
    let archived: BTreeSet<&std::path::Path> = current.iter().map(|row| row.disk.as_path()).collect();
    for path in &changed {
        match extension(path).as_str() {
            "dmm" => return Err(format!("map changed: {}", path.display())),
            "dmf" => return Err(format!("included skin changed: {}", path.display())),
            _ if !archived.contains(path.as_path()) => {
                return Err(format!("included file changed: {}", path.display()))
            }
            _ => {}
        }
    }
    let old = &base.resources;
    if old.len() != current.len()
        || old.iter().zip(current.iter()).any(|(old, new)| old.alias != new.alias || old.disk != new.disk)
    {
        return Err("resource roster changed".into());
    }
    let changed: BTreeSet<&std::path::Path> = changed.iter().map(std::path::PathBuf::as_path).collect();
    let mut forward = Renames::new();
    let mut backward = Renames::new();
    for (old, new) in old.iter().zip(current.iter()) {
        if (old.content != new.content) != changed.contains(new.disk.as_path()) {
            return Err(format!("{}: resource content and file content disagree", new.disk.display()));
        }
        if forward.insert(old.content, new.content).is_some_and(|held| held != new.content)
            || backward.insert(new.content, old.content).is_some_and(|held| held != old.content)
        {
            return Err("resources that shared a content no longer do (or the reverse)".into());
        }
    }
    forward.retain(|old, new| old != new);
    if forward.is_empty() {
        return Err("resource archive changed with no resource content".into());
    }
    Ok(Some(forward))
}

/// Whether a stored resource search that answered `recorded` and now answers `current` is explained by `renames`: the
/// same file, with the renamed content.
pub(crate) fn admits(renames: &Renames, recorded: u128, current: &dm_ir::ResolvedMeaning) -> bool {
    let dm_ir::ResolvedMeaning::Resource { path, content } = current else {
        return false;
    };
    let Some((&old, _)) = renames.iter().find(|(_, new)| **new == content.get()) else {
        return false;
    };
    crate::query_db::answer_hash(&dm_ir::ResolvedMeaning::Resource { path: *path, content: old.into() }) == recorded
}

/// The patch link tables with the renamed keys, and the permutation from the retained resource order to the fresh order
/// of the new key set.
pub(crate) fn rename(
    link: &crate::composition::PatchLink,
    projection: &crate::assets::ResourceProjection,
    renames: Renames,
) -> Result<ResourceRename, String> {
    if let Some(code) = link.initializers.iter().find(|code| code.reads_resource(&renames)) {
        return Err(format!("retained initializer {:?} links a changed resource", code.key));
    }
    let mut old: Vec<(u128, u32)> = link
        .tables
        .assignments()
        .iter()
        .filter_map(|(key, index)| match key {
            dm_link::Key::Resource(content) => Some((*content, *index)),
            _ => None,
        })
        .collect();
    // Assignments iterate in key order: the retained table is in fresh order when its indexes ascend without a gap.
    let start = old.first().map_or(0, |(_, index)| *index);
    if old.iter().enumerate().any(|(rank, (_, index))| *index != start + rank as u32) {
        return Err("retained resource table is not in content order".into());
    }
    let current: BTreeSet<u128> = projection
        .inventory
        .iter()
        .map(|entry| match entry.key {
            dm_link::Key::Resource(content) => Ok(content),
            other => Err(format!("resource inventory holds {other:?}")),
        })
        .collect::<Result<_, _>>()?;
    let renamed: BTreeSet<u128> =
        old.iter().map(|(content, _)| renames.get(content).copied().unwrap_or(*content)).collect();
    if renamed != current || renamed.len() != old.len() {
        return Err("renamed resource keys differ from this request's resources".into());
    }
    let fresh: BTreeMap<u128, u32> =
        current.iter().enumerate().map(|(rank, content)| (*content, start + rank as u32)).collect();
    let mut map: Vec<u32> = (0..start + old.len() as u32).collect();
    for (content, index) in old.drain(..) {
        map[index as usize] = fresh[&renames.get(&content).copied().unwrap_or(content)];
    }
    let tables = link
        .tables
        .with_resources(&projection.inventory, &renames, &map)
        .map_err(|error| format!("resource rename link: {error:?}"))?;
    Ok(ResourceRename { map, tables })
}

/// Renumber the retained model's resources and install this request's resource rows.
pub(crate) fn apply(
    model: &mut byond_dmb::dmb::Dmb,
    rename: &ResourceRename,
    projection: &crate::assets::ResourceProjection,
) -> Result<(), crate::composition::CompositionError> {
    let fail = |reason: String| crate::composition::CompositionError::NonContiguous(format!("resource rename: {reason}"));
    if rename.map.len() != model.resources.len() {
        return Err(fail(format!("{} resource rows for a map of {}", model.resources.len(), rename.map.len())));
    }
    model.remap_resources(&rename.map).map_err(|error| fail(error.to_string()))?;
    for (content, record) in &projection.records {
        let index = rename
            .tables
            .index(dm_link::Key::Resource(*content))
            .ok_or_else(|| fail(format!("{content:032x} has no index")))?;
        *model.resources.get_mut(index as usize).ok_or_else(|| fail(format!("index {index} out of range")))? =
            record.clone();
    }
    if projection.records.len() != model.resources.len() {
        return Err(fail("this request's resource rows do not cover the table".into()));
    }
    Ok(())
}
