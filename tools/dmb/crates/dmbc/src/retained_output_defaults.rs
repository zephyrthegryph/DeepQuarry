//! The Variables records of a pure numeric default edit (split from `retained_output`).
use super::*;

/// The Variables records of a pure numeric default edit, after proving the program text outside
/// bodies differs from the retained build's only in those defaults' own rows and that no text
/// reads one at compile time.
pub(super) fn default_edit_records(
    retained: &RetainedOutput<'_>,
    frontend: &dm_tree::frontend::ColdFrontend,
    image: &crate::composition::PatchImage,
    edits: &dm_tree::DefaultEdits,
    old: &SourceShape,
    new: &SourceShape,
) -> Result<Vec<(u32, u8, u32)>, String> {
    let text = frontend.expanded.text.as_str().as_bytes();
    let symbols = frontend.snapshot.tree.symbols();
    let mut names: Vec<Vec<u8>> = Vec::with_capacity(edits.edits.len());
    let mut values = Vec::with_capacity(edits.edits.len());
    for edit in &edits.edits {
        let name = symbols.text(edit.name).ok_or("edited var has no spelling")?;
        if reads_initial(text, name.as_bytes()) {
            return Err(format!("initial({name}) is read at compile time"));
        }
        let record = retained
            .generation
            .field_record(edit.owner, edit.name)
            .ok_or("edited var has no retained field record")?;
        let (kind, value, _) = image
            .rows
            .variable_record(record)
            .map_err(|error| format!("variable record: {error}"))?;
        if kind != 42 || value != edit.old_bits {
            return Err("retained record does not hold the old numeric default".into());
        }
        names.push(name.as_bytes().to_vec());
        values.push((record, 42u8, edit.value_bits));
    }
    let (Layout::Full(old_layout), Layout::Full(new_layout)) = (&old.layout, &new.layout) else {
        return Err("the retained output kept no program text to compare defaults against".into());
    };
    let (old_hashes, _) = skeleton_rows(old_layout, None);
    let (new_hashes, _) = skeleton_rows(new_layout, None);
    if old_hashes.len() != new_hashes.len() {
        return Err("declaration line count changed with the defaults".into());
    }
    let differing: std::collections::HashSet<usize> = old_hashes
        .iter()
        .zip(&new_hashes)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(index, _)| index)
        .collect();
    if differing.len() > edits.edits.len() {
        return Err(format!(
            "{} declaration lines changed for {} default edits",
            differing.len(),
            edits.edits.len()
        ));
    }
    let (_, old_text) = skeleton_rows(old_layout, Some(&differing));
    let (_, new_text) = skeleton_rows(new_layout, Some(&differing));
    for index in &differing {
        let (Some(before), Some(after)) = (old_text.get(index), new_text.get(index)) else {
            return Err("changed declaration line is not retained".into());
        };
        if !is_default_row_edit(before, after, &names) {
            return Err("a declaration line changed other than a numeric default".into());
        }
    }
    Ok(values)
}

/// `var/name = <number>` rows that differ only in the number, naming an edited var.
fn is_default_row_edit(before: &[u8], after: &[u8], names: &[Vec<u8>]) -> bool {
    let split = |row: &[u8]| -> Option<(Vec<u8>, Vec<u8>)> {
        let at = row.iter().position(|&byte| byte == b'=')?;
        Some((row[..at].trim_ascii().to_vec(), row[at + 1..].trim_ascii().to_vec()))
    };
    let (Some((head, old_value)), Some((new_head, new_value))) = (split(before), split(after)) else {
        return false;
    };
    let numeric = |value: &[u8]| {
        !value.is_empty()
            && value
                .iter()
                .all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b'x' | b'X' | b'.' | b'+' | b'-'))
    };
    if head != new_head || !numeric(&old_value) || !numeric(&new_value) {
        return false;
    }
    if head.iter().any(|byte| matches!(byte, b'(' | b')' | b',' | b'=' | b'"')) {
        return false;
    }
    names.iter().any(|name| {
        head.ends_with(name)
            && head.len().checked_sub(name.len()).is_some_and(|start| {
                start == 0 || !(head[start - 1].is_ascii_alphanumeric() || head[start - 1] == b'_')
            })
    })
}

