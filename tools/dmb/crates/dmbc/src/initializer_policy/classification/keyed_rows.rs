//! Classification rows by key (tools/dmb/doc/incremental_core.md section 23, piece 7).
//!
//! A published request leaves, per initializer write, the row its classification produced: the write itself, its
//! modifier fact and the classified write before token issuance, with the store variants (modifier and value) and the
//! receipts they were admitted by. A row's key is the write's modifier key (`modifier_facts::modifier_key_bytes`: the
//! context digest, the write's locator (`fragment_locator`: target, lexical owner and procedure, value kind) and how
//! many earlier writes of its lexical owner share that locator), so a write keeps its key while writes are added or
//! removed around it. Rows are grouped by lexical owner, in the owner's source order (the classification's buckets).
//!
//! The next request looks each write up by key: a write equal to its row's, whose class key is the row's and whose two
//! receipts hold (`ReceiptAdmission::first_changed_receipted`: a leaf the answer reader index holds clean is not asked
//! again) takes the row as it is: no store visit, no recording evaluator, no bind. Every other write takes the store
//! path (`modifier_facts::modifier_fact_one`, `artifact::classify_one_recorded`) and makes a new row. The pending lease
//! takes the published claims in one pass (`carry_published_claims`) and releases those of the rows not kept.
use super::*;
use crate::initializer_policy::modifier_facts::ModifierPart;
use std::collections::HashMap;

/// The value half of a row: the class key (with its duplicate count), the stored classification, its receipt and the
/// runtime value bound for the write (the classified write before token issuance is the classification plus this).
pub(crate) struct ValuePart {
    pub(crate) key: Arc<[u8]>,
    pub(crate) value: Arc<artifact::SemanticClassification>,
    pub(crate) receipt: crate::initializer_policy::current_admission::ResolverReceipt,
    pub(crate) runtime: Option<RuntimeValue>,
}
pub(crate) struct Row {
    /// The write's modifier key: the row's key.
    pub(crate) key: Arc<[u8]>,
    pub(crate) input: Arc<InitializerWrite>,
    pub(crate) fact: ModifierFact,
    pub(crate) modifier: Option<ModifierPart>,
    pub(crate) value: Option<ValuePart>,
}
impl Row {
    /// Whether the row holds both stored halves (only such a row can be taken as it is).
    pub(crate) fn complete(&self) -> bool {
        self.modifier.is_some() && self.value.is_some()
    }
    /// The store variants this row claims.
    fn parts(&self) -> (usize, usize) {
        (
            usize::from(self.modifier.is_some()),
            usize::from(self.value.is_some()),
        )
    }
}
/// The rows of one request, by lexical owner, each owner's rows in its source order.
pub(crate) struct KeyedRows {
    pub(crate) owners: HashMap<SymbolId, Arc<[Arc<Row>]>>,
    /// Variants the rows claim in the modifier and the value store.
    pub(crate) claims: (usize, usize),
    pub(crate) rows: usize,
}
impl KeyedRows {
    pub(crate) fn new(owners: HashMap<SymbolId, Arc<[Arc<Row>]>>) -> Self {
        let mut claims = (0, 0);
        let mut rows = 0;
        for bucket in owners.values() {
            rows += bucket.len();
            for row in bucket.iter() {
                let (modifier, value) = row.parts();
                claims.0 += modifier;
                claims.1 += value;
            }
        }
        Self {
            owners,
            claims,
            rows,
        }
    }
}
/// One owner's previous rows, found by key: at the write's own position first (an owner whose writes did not move),
/// else through an index of the owner's rows built when first needed.
pub(crate) struct BucketRows<'a> {
    rows: &'a [Arc<Row>],
    index: std::cell::OnceCell<HashMap<&'a [u8], usize>>,
}
impl<'a> BucketRows<'a> {
    pub(crate) fn new(rows: Option<&'a Arc<[Arc<Row>]>>) -> Self {
        Self {
            rows: rows.map_or(&[], |rows| &rows[..]),
            index: Default::default(),
        }
    }
    pub(crate) fn find(&self, local: usize, key: &[u8]) -> Option<&'a Arc<Row>> {
        if let Some(row) = self.rows.get(local).filter(|row| row.key.as_ref() == key) {
            return Some(row);
        }
        if self.rows.is_empty() {
            return None;
        }
        let rows = self.rows;
        let index = self.index.get_or_init(|| {
            rows.iter()
                .enumerate()
                .map(|(index, row)| (row.key.as_ref(), index))
                .collect()
        });
        index.get(key).map(|&index| &rows[index])
    }
}
/// Release the claims of the previous rows the current request did not keep: a part is kept while a current row of the
/// same owner holds the same variant (a store visit of a changed write can take a previous row's variant). Returns the
/// claims released (modifier, value).
pub(crate) fn release_unkept(
    previous: &KeyedRows,
    current: &HashMap<SymbolId, Arc<[Arc<Row>]>>,
    store: &artifact::InitializerArtifacts,
) -> (usize, usize) {
    let mut released = (0, 0);
    for (owner, held) in &previous.owners {
        let now = current.get(owner);
        if now.is_some_and(|now| Arc::ptr_eq(now, held)) {
            continue;
        }
        let mut kept = std::collections::HashSet::new();
        for row in now.into_iter().flat_map(|rows| rows.iter()) {
            kept.insert(Arc::as_ptr(row) as usize);
            if let Some(part) = &row.modifier {
                kept.insert(Arc::as_ptr(&part.value) as usize);
            }
            if let Some(part) = &row.value {
                kept.insert(Arc::as_ptr(&part.value) as usize);
            }
        }
        for row in held.iter() {
            if kept.contains(&(Arc::as_ptr(row) as usize)) {
                continue;
            }
            if let Some(part) = row
                .modifier
                .as_ref()
                .filter(|part| !kept.contains(&(Arc::as_ptr(&part.value) as usize)))
            {
                released.0 += usize::from(store.modifiers.release_claim(&row.key, &part.value));
            }
            if let Some(part) = row
                .value
                .as_ref()
                .filter(|part| !kept.contains(&(Arc::as_ptr(&part.value) as usize)))
            {
                released.1 += usize::from(store.release_value_claim(&part.key, &part.value));
            }
        }
    }
    released
}
