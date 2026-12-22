use super::*;
use dm_syntax::BoundaryCheckpoint;
use std::ops::{ControlFlow, Range};

pub(super) struct Part {
    pub range: Range<usize>,
    pub end: Option<BoundaryCheckpoint>,
    pub prior: Option<usize>,
}

// A change can extend a comment, string, or indentation context arbitrarily
// far. Stop only at an independently rediscovered group boundary with the
// same scanner state in a suffix certified by the expander.
pub(super) fn partition(
    expanded: &regions::ExpandedRegions,
    previous: Option<&Revision>,
    mut emit: impl FnMut(Part),
) -> Result<()> {
    let text = expanded.text.as_str();
    let mut cursor = 0;
    let mut incomplete = false;
    let mut push = |part: Part| {
        if cursor > part.range.start || !text[cursor..part.range.start].trim().is_empty() {
            incomplete = true;
        }
        cursor = part.range.end;
        emit(part);
    };
    let mut start = BoundaryCheckpoint::default();
    let mut suffix = None;
    if let Some(old) = previous {
        if let Some(proof) = expanded
            .carried
            .as_ref()
            .filter(|p| p.describes(&expanded.text, &old.expanded.text.downgrade()))
        {
            if let Some(run) = proof
                .runs
                .first()
                .filter(|r| r.start == 0 && r.previous_start == 0)
            {
                for (i, c) in old.chunks.iter().enumerate() {
                    let Some(end) = c.end.filter(|end| end.offset() < run.len) else {
                        break;
                    };
                    push(Part {
                        range: c.offset..end.offset(),
                        end: Some(end),
                        prior: Some(i),
                    });
                    start = end;
                }
            }
            if let Some(run) = proof.runs.last().filter(|r| {
                r.start + r.len == text.len()
                    && r.previous_start + r.len == old.expanded.text.as_str().len()
            }) {
                suffix = Some((old, run));
            }
        }
    }
    let (report, stop) = dm_syntax::scan_stable_source_chunks_from(
        text,
        start,
        text.len().max(1),
        32,
        |s, offset, end| {
            push(Part {
                range: offset..offset + s.len(),
                end,
                prior: None,
            });
            if let (Some(cp), Some((old, run))) = (end, suffix) {
                if cp.offset() >= run.start {
                    let at = run.previous_start + (cp.offset() - run.start);
                    if let Ok(i) = old.chunks.binary_search_by_key(&at, |c| c.offset) {
                        if i > 0 && old.chunks[i - 1].end == Some(cp.at_offset(at)) {
                            return ControlFlow::Break(i);
                        }
                    }
                }
            }
            ControlFlow::Continue(())
        },
    )
    .map_err(|e| format!("invalid scanner checkpoint {e:?}"))?;
    if let (ControlFlow::Break(i), Some((old, run))) = (stop, suffix) {
        let shift = |p| run.start + (p - run.previous_start);
        for (j, c) in old.chunks.iter().enumerate().skip(i) {
            let end = c.end.map(|cp| cp.at_offset(shift(cp.offset())));
            push(Part {
                range: shift(c.offset)..end.map_or(text.len(), |cp| cp.offset()),
                end,
                prior: Some(j),
            })
        }
    }
    if report.skipped_declarations != 0 {
        return Err("oversized declaration".into());
    }
    if incomplete {
        return Err("incomplete source partition".into());
    }
    if !text[cursor..].trim().is_empty() {
        return Err("missing end of source".into());
    }
    Ok(())
}
