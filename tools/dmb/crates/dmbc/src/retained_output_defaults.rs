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
) -> Result<Vec<(u32, u8, VariableValue)>, String> {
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
        let held = match edit.old {
            dm_tree::DefaultLiteral::Null => kind == 0 && value == 0,
            dm_tree::DefaultLiteral::Number(bits) => kind == 42 && value == bits,
            // The string id is checked by the model path, which holds the string table.
            dm_tree::DefaultLiteral::Text(_) => kind == 6,
        };
        if !held {
            return Err("retained record does not hold the old default".into());
        }
        names.push(name.as_bytes().to_vec());
        let (kind, value) = match edit.new {
            dm_tree::DefaultLiteral::Null => (0u8, VariableValue::Retyped(0)),
            dm_tree::DefaultLiteral::Number(bits) if matches!(edit.old, dm_tree::DefaultLiteral::Number(_)) => {
                (42u8, VariableValue::Raw(bits))
            }
            dm_tree::DefaultLiteral::Number(bits) => (42u8, VariableValue::Retyped(bits)),
            dm_tree::DefaultLiteral::Text(literal) => {
                let spelled = symbols.text(literal).ok_or("edited var default has no spelling")?;
                let inner = spelled
                    .strip_prefix('"')
                    .and_then(|rest| rest.strip_suffix('"'))
                    .ok_or("edited var default is not a string literal")?;
                (6u8, VariableValue::Text(inner.as_bytes().to_vec()))
            }
        };
        values.push((record, kind, value));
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

/// `var/name [= <default>]` rows that differ only in the default (a number, a string literal or none), naming an edited var.
fn is_default_row_edit(before: &[u8], after: &[u8], names: &[Vec<u8>]) -> bool {
    // The head is everything before the first `=`; a head holds no quote, bracket or `=`, so the first `=` ends it.
    let split = |row: &[u8]| -> (Vec<u8>, Option<Vec<u8>>) {
        match row.iter().position(|&byte| byte == b'=') {
            Some(at) => (row[..at].trim_ascii().to_vec(), Some(row[at + 1..].trim_ascii().to_vec())),
            None => (row.trim_ascii().to_vec(), None),
        }
    };
    let (head, old_value) = split(before);
    let (new_head, new_value) = split(after);
    let plain = |value: &Option<Vec<u8>>| match value {
        None => true,
        Some(value) => {
            let numeric = !value.is_empty()
                && value
                    .iter()
                    .all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b'x' | b'X' | b'.' | b'+' | b'-'));
            let text = value.len() >= 2
                && value[0] == b'"'
                && value[value.len() - 1] == b'"'
                && !value[1..value.len() - 1].iter().any(|byte| matches!(byte, b'"' | b'\\' | b'['));
            numeric || text
        }
    };
    if head != new_head || !plain(&old_value) || !plain(&new_value) {
        return false;
    }
    if head.iter().any(|byte| matches!(byte, b'(' | b')' | b',' | b'=' | b'"' | b'[' | b'{')) {
        return false;
    }
    names.iter().any(|name| {
        head.ends_with(name)
            && head.len().checked_sub(name.len()).is_some_and(|start| {
                start == 0 || !(head[start - 1].is_ascii_alphanumeric() || head[start - 1] == b'_')
            })
    })
}
