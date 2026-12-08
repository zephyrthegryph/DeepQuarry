//! Stable class slots written in class order (tools/dmb/doc/incremental_core.md, "Stable type slots"). A composed
//! model numbers its classes by slot, a number an unrelated added or removed class never moves; `ClassOrder` gives each
//! slot's index in the written class table (DreamMaker's order, which `typesof()` observes). The writer places every
//! class at its index and translates every class id it writes, with the rule `Dmb::renumber_classes` applies: class
//! record parents, mob and instance classes, class-tagged variable values, the world's class slots, and the class-tagged
//! values of code lists and class value lists (their sites). A decoded image's order is the identity.
use super::*;
use crate::operands::{Value, ValueKind};
use std::sync::Arc;

/// `positions[slot]` is the written class index of the class in that slot; absent: the identity.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassOrder(Option<Arc<[u32]>>);
impl ClassOrder {
    /// The order with these positions (a permutation of the slots); the identity when every slot is its own position.
    pub fn from_positions(positions: Vec<u32>) -> io::Result<Self> {
        let mut seen = vec![false; positions.len()];
        for &position in &positions {
            match seen.get_mut(position as usize) {
                Some(taken) if !*taken => *taken = true,
                _ => return Err(invalid("class order is not a permutation of its slots")),
            }
        }
        if positions.iter().enumerate().all(|(slot, &position)| slot as u32 == position) {
            return Ok(Self(None));
        }
        Ok(Self(Some(positions.into())))
    }
    /// The order of shared positions (a link's class order, `None`: the identity), checked like `from_positions`; the
    /// positions are kept, not copied.
    pub fn from_shared(positions: Option<&Arc<[u32]>>) -> io::Result<Self> {
        let Some(positions) = positions else {
            return Ok(Self(None));
        };
        match Self::from_positions(positions.to_vec())? {
            Self(None) => Ok(Self(None)),
            Self(Some(_)) => Ok(Self(Some(Arc::clone(positions)))),
        }
    }
    /// A procedure's code words with every class id written at its position, for a row spliced into a written image
    /// (`ListRowImage::splice`); `None` under the identity.
    pub fn translate_code(&self, words: &[u32]) -> io::Result<Option<Vec<u32>>> {
        if self.is_identity() {
            return Ok(None);
        }
        let sites = class_sites(ClassRow::Code, words)?;
        translate(words, &sites, self).map(Some)
    }
    /// The slot of the class written at each position (the inverse), `None` under the identity.
    pub fn slots(&self) -> Option<Vec<u32>> {
        self.slots_in_order(self.0.as_ref()?.len()).ok().flatten()
    }
    pub fn is_identity(&self) -> bool {
        self.0.is_none()
    }
    /// Each slot's position, or None for the identity.
    pub fn positions(&self) -> Option<&[u32]> {
        self.0.as_deref()
    }
    /// The written index of the class in `slot` (`NONE` stays `NONE`).
    pub fn position(&self, slot: u32) -> u32 {
        match &self.0 {
            Some(positions) if slot != NONE => positions.get(slot as usize).copied().unwrap_or(slot),
            _ => slot,
        }
    }
    /// Same positions (by pointer first).
    pub(super) fn same(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }
    /// The slot written at each index, after checking the order covers `classes` slots.
    pub(super) fn slots_in_order(&self, classes: usize) -> io::Result<Option<Vec<u32>>> {
        let Some(positions) = &self.0 else {
            return Ok(None);
        };
        if positions.len() != classes {
            return Err(invalid("class order does not cover the class table"));
        }
        let mut slots = vec![0; classes];
        for (slot, &position) in positions.iter().enumerate() {
            slots[position as usize] = slot as u32;
        }
        Ok(Some(slots))
    }
    /// A variable record's value, translated when it is a class id (`renumber_classes`'s rule).
    pub(super) fn variable_value(&self, kind: u8, value: u32) -> u32 {
        if self.0.is_some() && kind != 42 && kind != 62 && super::renumber::class_tagged(kind, value) {
            self.position(value)
        } else {
            value
        }
    }
}

/// A list row that holds class ids: a procedure's code or a class's (variable, value) pairs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClassRow {
    Code,
    Values,
}

/// The rows of `dmb` that hold class ids, by list index (`renumber_classes`'s roles).
pub(super) fn class_rows(dmb: &Dmb) -> io::Result<Vec<Option<ClassRow>>> {
    let mut rows = vec![None; dmb.lists.len()];
    for class in &dmb.classes {
        for id in [class.initialized_variable_list_id(), class.overriding_variable_list_id()] {
            if let Some(row) = rows.get_mut(id as usize).filter(|_| id != NONE) {
                *row = Some(ClassRow::Values);
            }
        }
    }
    for (index, proc) in dmb.procs.iter().enumerate() {
        if dmb.is_reserved_proc_slot(index) {
            continue;
        }
        let id = proc.code_locals_args[0];
        if let Some(row) = rows.get_mut(id as usize).filter(|_| id != NONE) {
            if *row == Some(ClassRow::Values) {
                return Err(invalid("a list is both code and class values"));
            }
            *row = Some(ClassRow::Code);
        }
    }
    Ok(rows)
}

fn class_value(value: &Value) -> bool {
    value.kind() != ValueKind::Number && super::renumber::class_tagged(value.tag(), value.id())
}

/// The word offset of each class-tagged value of a row (its tag word; the id's low half is the next word).
pub(super) fn class_sites(role: ClassRow, words: &[u32]) -> io::Result<Arc<[u32]>> {
    let sites = match role {
        ClassRow::Code => crate::bytecode::value_sites(words, class_value).map_err(|error| io::Error::new(ErrorKind::InvalidData, error.reason))?,
        ClassRow::Values => {
            let mut sites = Vec::new();
            let mut at = 0;
            while at < words.len() {
                at += 1;
                let (value, used) = Value::decode(words.get(at..).unwrap_or(&[])).map_err(|error| io::Error::new(ErrorKind::InvalidData, error.reason))?;
                if class_value(&value) {
                    sites.push(at as u32);
                }
                at += used;
            }
            sites
        }
    };
    Ok(sites.into())
}

/// `words` with the class id at each site written at its position.
pub(super) fn translate(words: &[u32], sites: &[u32], order: &ClassOrder) -> io::Result<Vec<u32>> {
    let mut out = words.to_vec();
    for (&site, pair) in sites.iter().zip(translate_sites(words, sites, order)?) {
        out[site as usize..site as usize + 2].copy_from_slice(&pair);
    }
    Ok(out)
}

/// A row's certified bytes (`u16` count, then one object per word, of any earlier order) with its class sites written
/// for `order` from the row's own words; `true` when a translated word does not fit a 16-bit object.
pub(super) fn patch_row_bytes(
    bytes: &[u8],
    words: &[u32],
    sites: &[u32],
    order: &ClassOrder,
    width: usize,
) -> io::Result<(Vec<u8>, bool)> {
    let translated = translate_sites(words, sites, order)?;
    let mut out = bytes.to_vec();
    let mut overflow = false;
    for (site, pair) in sites.iter().zip(translated) {
        for (offset, word) in pair.into_iter().enumerate() {
            let at = 2 + (*site as usize + offset) * width;
            let field = out.get_mut(at..at + width).ok_or_else(|| invalid("class site outside its row bytes"))?;
            if width == 2 {
                overflow |= word > u16::MAX as u32;
                field.copy_from_slice(&(word as u16).to_le_bytes());
            } else {
                field.copy_from_slice(&word.to_le_bytes());
            }
        }
    }
    Ok((out, overflow))
}

/// The two words of each site written for `order`.
fn translate_sites(words: &[u32], sites: &[u32], order: &ClassOrder) -> io::Result<Vec<[u32; 2]>> {
    sites
        .iter()
        .map(|&site| {
            let at = site as usize;
            let (Some(&tag_word), Some(&data_word)) = (words.get(at), words.get(at + 1)) else {
                return Err(invalid("class site outside its row"));
            };
            let id = order.position(((tag_word & 0xff00) << 8) | (data_word & 0xffff));
            Ok([(tag_word & !0xff00) | ((id >> 8) & 0xff00), (data_word & !0xffff) | (id & 0xffff)])
        })
        .collect()
}

/// The class sites of every class row of a model written under a non-identity order: carried from `previous` for a row
/// it certified (the same words), found by walking the row otherwise, on the executor when there are many.
pub(super) fn sites_for(
    dmb: &Dmb,
    roles: &[Option<ClassRow>],
    previous: Option<&super::word_lists::ListEncoding>,
    walk: bool,
    executor: Option<&dm_exec::BuildExecutor>,
) -> io::Result<Vec<Option<Arc<[u32]>>>> {
    let rows = dmb.lists.storage();
    let mut sites: Vec<Option<Arc<[u32]>>> = vec![None; rows.len()];
    let mut missing = Vec::new();
    for (index, role) in roles.iter().enumerate() {
        let Some(role) = role else { continue };
        match previous.and_then(|previous| previous.sites(&rows[index], index)) {
            Some(known) => sites[index] = Some(known),
            None if walk => missing.push((index, *role)),
            None => {}
        }
    }
    let _timer = (!missing.is_empty()).then(|| dm_profile::detail_timer("dmb.class_sites_walk"));
    match executor.filter(|executor| executor.workers() > 1 && missing.len() >= 256) {
        None => {
            for (index, role) in missing {
                sites[index] = Some(class_sites(role, &rows[index])?);
            }
        }
        Some(executor) => {
            let chunks: Vec<&[(usize, ClassRow)]> = missing.chunks(missing.len().div_ceil(executor.workers() * 4)).collect();
            let mut outputs: Vec<Option<io::Result<Vec<Arc<[u32]>>>>> = (0..chunks.len()).map(|_| None).collect();
            let scoped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                executor.scope(|scope| {
                    for (chunk, output) in chunks.iter().zip(&mut outputs) {
                        scope.spawn(move |_| {
                            *output = Some(chunk.iter().map(|(index, role)| class_sites(*role, &rows[*index])).collect());
                        });
                    }
                });
            }));
            if scoped.is_err() {
                return Err(io::Error::other("class site worker panicked"));
            }
            for (chunk, output) in chunks.iter().zip(outputs) {
                let found = output.ok_or_else(|| io::Error::other("class site worker omitted its result"))??;
                for ((index, _), row) in chunk.iter().zip(found) {
                    sites[*index] = Some(row);
                }
            }
        }
    }
    Ok(sites)
}

#[cfg(test)]
#[path = "dmb_class_order_tests.rs"]
mod tests;
