//! The one numbering policy. `stabilize` (the full build with previous bindings) and the link session (the delta
//! build, `session.rs`) both number a table through these functions, so a delta build and a full build with the
//! previous bindings give identical indexes (`DMB_LINK_VERIFY=1` compares them exactly).
//!
//! Rule (doc `incremental_core.md`, "Incremental link and composition", 3.3): a table whose complete order is
//! supplied (`orders`: the class table) takes that order. Any other table keeps every surviving index; each index
//! a removed key leaves is filled by moving the highest-indexed survivor down (swap-remove), lowest hole first,
//! until no hole is left below the highest survivor; fresh keys are then appended after the highest occupied index
//! in the table's fresh order. A table whose previous rows do not fit that rule (a row under the reserved prefix,
//! a pin above or onto a previous row, a hole the previous numbering already had) renumbers from its full fresh
//! order, as before.
use super::*;

/// What `carry_table` decided for one table.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Carry {
    /// The table renumbers from its complete fresh order (no previous index is kept).
    Renumber,
    /// Every survivor's final index (moved ones included), and the survivors that moved `(key, old, new)`.
    Pins {
        pins: Vec<(Key, u32)>,
        moved: Vec<(Key, u32, u32)>,
    },
}

/// `rows`: the previous assignment's rows of `table` whose key is not pinned by `fixed` now, present or not.
/// `fixed`: the indexes of the table's current pins. `prefix`: the table's reserved physical prefix, if any.
pub(crate) fn carry_table(
    table: Table,
    rows: &[(Key, u32)],
    present: impl Fn(&Key) -> bool,
    fixed: &[u32],
    prefix: Option<u32>,
) -> Carry {
    // The resource table stays in content-key order: a changed file is a rename of its key, and the resource rename patch
    // (dmbc retained_output_resources.rs) permutes a table in that order. It goes when F deletes that patch.
    if rows.is_empty() || table == Table::Resource {
        return Carry::Renumber;
    }
    if let Some(prefix) = prefix {
        if rows.iter().any(|(_, index)| *index < prefix) {
            return Carry::Renumber;
        }
    }
    let highest = rows.iter().map(|(_, index)| *index).max().unwrap_or(0);
    let start = prefix.unwrap_or(0);
    // A bitmap over [start, highest]: previous rows and pins at or above the start.
    let span = (highest - start) as usize + 1;
    let mut filled = vec![false; span];
    for (_, index) in rows {
        filled[(index - start) as usize] = true;
    }
    // A pin above the highest previous row or onto a previous row's index renumbers the table.
    for &index in fixed {
        if index > highest || (index >= start && filled[(index - start) as usize]) {
            return Carry::Renumber;
        }
    }
    for &index in fixed {
        if index >= start {
            filled[(index - start) as usize] = true;
        }
    }
    let holes = filled
        .iter()
        .enumerate()
        .filter(|(offset, filled)| !**filled && !is_reserved_table_index(table, start + *offset as u32))
        .count();
    if std::env::var_os("DMB_TIMINGS_DETAIL").is_some_and(|value| value == "1") {
        dm_profile::detail_note(format_args!(
            "detail stable link {table:?}: rows={} start={start} highest={highest} holes={holes}",
            rows.len()
        ));
    }
    if holes != 0 {
        return Carry::Renumber;
    }
    // Swap-remove: survivors ascending by index; removed indexes ascending are the holes to fill.
    let mut survivors: Vec<(Key, u32)> = rows.iter().copied().filter(|(key, _)| present(key)).collect();
    survivors.sort_unstable_by_key(|(_, index)| *index);
    let mut holes: Vec<u32> = rows
        .iter()
        .filter(|(key, _)| !present(key))
        .map(|(_, index)| *index)
        .collect();
    holes.sort_unstable();
    let mut pins = Vec::with_capacity(survivors.len());
    let mut moved = Vec::new();
    let mut next_hole = holes.into_iter().peekable();
    while let Some(&hole) = next_hole.peek() {
        match survivors.last() {
            Some(&(key, index)) if index > hole => {
                survivors.pop();
                next_hole.next();
                moved.push((key, index, hole));
                pins.push((key, hole));
            }
            _ => break,
        }
    }
    pins.extend(survivors);
    Carry::Pins { pins, moved }
}

/// How many reserved indexes of `table` lie in `[low, high]` (`is_reserved_table_index`), without visiting each.
pub(crate) fn reserved_between(table: Table, low: u32, high: u32) -> u64 {
    if low > high {
        return 0;
    }
    let overlap = |from: u32, to: u32| {
        let (first, last) = (low.max(from), high.min(to));
        if first <= last { u64::from(last - first) + 1 } else { 0 }
    };
    match table {
        Table::String => overlap(0xffcd, 0xfff1) + overlap(0xffff, 0xffff),
        Table::Procedure | Table::List => overlap(0xffff, 0xffff),
        _ => 0,
    }
}

/// Allocate `keys` in order after the table's highest occupied index (or its prefix), skipping reserved indexes.
pub(crate) fn allocate(
    table: Table,
    highest_occupied: Option<u32>,
    prefix: u32,
    keys: impl IntoIterator<Item = Key>,
    mut assign: impl FnMut(Key, u32),
) -> Result<(), LinkError> {
    let mut next = highest_occupied
        .map(|index| u64::from(index) + 1)
        .unwrap_or(0)
        .max(u64::from(prefix));
    for key in keys {
        while u32::try_from(next).is_ok_and(|index| is_reserved_table_index(table, index)) {
            next += 1;
        }
        let index = u32::try_from(next).map_err(|_| LinkError::IndexOverflow(table))?;
        assign(key, index);
        next += 1;
    }
    Ok(())
}

/// Number a table whose complete order is supplied: index = position in the order, skipping reserved indexes.
/// `pinned(key)` is the key's current pin, `occupied(index)` whether a pin of the table holds the index.
/// The checks and their order are the full build's.
pub(crate) fn number_by_order(
    table: Table,
    order: &[Key],
    table_keys: usize,
    present: impl Fn(&Key) -> bool,
    pinned: impl Fn(&Key) -> Option<u32>,
    occupied: impl Fn(u32) -> bool,
    prefix: u32,
    mut assign: impl FnMut(Key, u32),
) -> Result<(), LinkError> {
    let mut seen = FxHashSet::default();
    for key in order {
        if key.table() != table {
            return Err(LinkError::WrongTable(*key));
        }
        if !present(key) {
            return Err(LinkError::UnknownKey(*key));
        }
        if !seen.insert(*key) {
            return Err(LinkError::DuplicateOrder(*key));
        }
    }
    if seen.len() != table_keys {
        return Err(LinkError::IncompleteOrder(table));
    }
    let mut next = 0u64;
    let mut taken = FxHashSet::default();
    for key in order {
        while u32::try_from(next).is_ok_and(|index| is_reserved_table_index(table, index)) {
            next += 1;
        }
        let index = u32::try_from(next).map_err(|_| LinkError::IndexOverflow(table))?;
        next += 1;
        let fixed = pinned(key);
        if fixed.is_some_and(|fixed| fixed != index) {
            return Err(LinkError::OrderConflictsFixed(*key));
        }
        if fixed.is_none() && (occupied(index) || taken.contains(&index)) {
            return Err(LinkError::FixedIndexCollision(table, index));
        }
        if fixed.is_none() && index < prefix {
            return Err(LinkError::ReservedIndex(table, index));
        }
        taken.insert(index);
        assign(*key, index);
    }
    Ok(())
}

/// The table whose indexes are slots (doc `incremental_core.md`, "Stable type slots"): its supplied order is observable
/// (`typesof()`), so the order gives each key its position, while the index every row and word carries is a slot that
/// survives an order change. Only the final `.dmb` write maps a slot to its position (`byond_dmb::dmb::ClassOrder`).
pub(crate) const SLOTTED: Table = Table::Type;

/// Slots of the ordered table `SLOTTED`. `positions`: every key at its position (`number_by_order`, pins included).
/// `rows`: the previous assignment's rows whose key is not pinned now. Survivors keep their slot by `carry_table`
/// (swap-remove fills the slot a removed key leaves); fresh keys take the next slots in order sequence. Without previous
/// rows, or when they do not carry, the slots are the positions. Returns the slot assignment (pins first) and each
/// slot's position (`None`: every slot is its position).
pub(crate) fn slot_ordered(
    table: Table,
    positions: &[(Key, u32)],
    rows: &[(Key, u32)],
    fixed: &[(Key, u32)],
    present: impl Fn(&Key) -> bool,
    prefix: Option<u32>,
) -> Result<(Vec<(Key, u32)>, Option<std::sync::Arc<[u32]>>), LinkError> {
    let fixed_indexes: Vec<u32> = fixed.iter().map(|(_, index)| *index).collect();
    let pins = match carry_table(table, rows, &present, &fixed_indexes, prefix) {
        Carry::Renumber => return Ok((positions.to_vec(), None)),
        Carry::Pins { pins, .. } => pins,
    };
    let pinned: FxHashSet<Key> = fixed.iter().map(|(key, _)| *key).collect();
    let kept: FxHashSet<Key> = pins.iter().map(|(key, _)| *key).collect();
    let mut assignment: Vec<(Key, u32)> = fixed.to_vec();
    assignment.extend(pins);
    let highest = assignment.iter().map(|(_, index)| *index).max();
    let mut in_order: Vec<(Key, u32)> = positions
        .iter()
        .copied()
        .filter(|(key, _)| !pinned.contains(key) && !kept.contains(key))
        .collect();
    in_order.sort_unstable_by_key(|(_, position)| *position);
    allocate(table, highest, prefix.unwrap_or(0), in_order.into_iter().map(|(key, _)| key), |key, index| {
        assignment.push((key, index))
    })?;
    let position_of: FxHashMap<Key, u32> = positions.iter().copied().collect();
    let mut by_slot = vec![u32::MAX; assignment.len()];
    for &(key, slot) in &assignment {
        let position = *position_of.get(&key).ok_or(LinkError::UnknownKey(key))?;
        let entry = by_slot.get_mut(slot as usize).ok_or(LinkError::IncompleteOrder(table))?;
        if *entry != u32::MAX {
            return Err(LinkError::FixedIndexCollision(table, slot));
        }
        *entry = position;
    }
    if by_slot.iter().any(|position| *position == u32::MAX) || assignment.len() != positions.len() {
        return Err(LinkError::IncompleteOrder(table));
    }
    let identity = by_slot.iter().enumerate().all(|(slot, position)| slot as u32 == *position);
    Ok((assignment, (!identity).then(|| by_slot.into())))
}

pub(crate) use crate::sharded::FxHashSet;

#[cfg(test)]
mod tests {
    use super::*;
    fn string(n: u32) -> Key {
        Key::String(SymbolId::of(&format!("s{n}")))
    }
    #[test]
    fn removed_rows_are_filled_by_the_highest_survivor_lowest_hole_first() {
        let rows: Vec<_> = (0..6).map(|n| (string(n), 10 + n)).collect();
        let gone = [string(1), string(3)];
        let carry = carry_table(Table::String, &rows, |key| !gone.contains(key), &[], Some(10));
        let Carry::Pins { mut pins, moved } = carry else {
            panic!("table carries")
        };
        pins.sort_by_key(|(_, index)| *index);
        assert_eq!(moved, vec![(string(5), 15, 11), (string(4), 14, 13)]);
        assert_eq!(
            pins,
            vec![(string(0), 10), (string(5), 11), (string(2), 12), (string(4), 13)]
        );
    }
    #[test]
    fn reserved_between_counts_every_reserved_index_in_range() {
        for table in [Table::String, Table::Procedure, Table::List, Table::Type] {
            for (low, high) in [(0, 10), (0xffc0, 0xffd0), (0xffcd, 0xfff1), (0xfff0, 0x10010), (0xffff, 0xffff), (0x10000, 0x20000), (5, 4)] {
                let brute = (u64::from(low)..=u64::from(high))
                    .filter(|index| is_reserved_table_index(table, *index as u32))
                    .count() as u64;
                assert_eq!(reserved_between(table, low, high), brute, "{table:?} {low:#x}..={high:#x}");
            }
        }
    }
    #[test]
    fn rows_that_do_not_fit_renumber() {
        let rows = vec![(string(0), 3), (string(1), 5)];
        assert_eq!(carry_table(Table::String, &rows, |_| true, &[], None), Carry::Renumber);
        assert_eq!(carry_table(Table::String, &rows, |_| true, &[], Some(4)), Carry::Renumber);
        let rows = vec![(string(0), 3), (string(1), 4)];
        assert_eq!(carry_table(Table::String, &rows, |_| true, &[9], None), Carry::Renumber);
        assert_eq!(carry_table(Table::String, &rows, |_| true, &[4], None), Carry::Renumber);
        assert!(matches!(carry_table(Table::String, &rows, |_| true, &[2], Some(2)), Carry::Pins { .. }));
    }
}
