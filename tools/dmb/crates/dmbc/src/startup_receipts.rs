//! Per-procedure startup receipts (tools/dmb/doc/incremental_core.md section 20, part 3).
//!
//! Startup admitted every procedure's static layout on every request (a sort of its declarations and a store lookup each,
//! 120k procedures) and interned every capture's spellings into a new overlay. A receipt per procedure position records
//! what the last request admitted there and the certificate it was admitted under:
//!
//! - layouts: the procedure identity and the canonical declaration roster the plan was bound from (held by pointer, so it
//!   cannot be freed and reissued at the same address), or "no declarations". A plan with the same certificate has the
//!   same layout; only the others are sorted, compared and looked up.
//! - spellings: the captured symbol table is the last request's `Arc` when it holds the same spellings over the same parent,
//!   and the link inventory's spellings are interned over it by difference: the last request's overlay, with the spellings
//!   that left the list removed (reference counted per name, so a name another entry still spells stays) and the new ones
//!   interned. An unchanged list keeps the overlay itself.
//!
//! `DMB_STARTUP_RECEIPTS_VERIFY=1` admits every procedure the full way as well and reports a carried layout that differs, and
//! interns every spelling afresh and compares the overlays.
use dm_ir::{ProcedureIdentity, ProcedureStaticDeclaration};
use dm_tree::procedure_statics::{StaticLayout, StaticPlan};
use dm_ir::{SymbolId, SymbolTable};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub(crate) fn verify_enabled() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_STARTUP_RECEIPTS_VERIFY").is_some_and(|value| value == "1"))
}

type Roster = Arc<[Arc<ProcedureStaticDeclaration>]>;

/// What one position admitted: its procedure, the roster its plan was bound from (`None`: a plan with no declarations
/// that names no roster), and the layout.
pub(crate) struct LayoutReceipt {
    procedure: ProcedureIdentity,
    owner: Option<Roster>,
    empty: bool,
    layout: Arc<StaticLayout>,
}
impl LayoutReceipt {
    pub(crate) fn new(plan: &StaticPlan, owner: Option<&Roster>, layout: &Arc<StaticLayout>) -> Self {
        Self {
            procedure: plan.procedure,
            owner: owner.cloned(),
            empty: owner.is_none() && plan.declarations.is_empty(),
            layout: Arc::clone(layout),
        }
    }
}

/// The last request's layout receipts, in its procedure list's order.
pub(crate) struct Layouts(Vec<LayoutReceipt>);
/// A receipt is found by an aligned cursor over the last request's list: the procedure at the cursor, or within this
/// many receipts after it (a procedure added or removed before it shifts its position, not its certificate).
const ALIGN_WINDOW: usize = 256;
impl Layouts {
    /// The layout the last request admitted for this plan's procedure, when the plan has the same certificate. `cursor`
    /// follows the last request's list across one pass over the plans in order (start it at 0).
    pub(crate) fn carried(&self, cursor: &mut usize, plan: &StaticPlan, owner: Option<&Roster>) -> Option<Arc<StaticLayout>> {
        let at = self.0[(*cursor).min(self.0.len())..]
            .iter()
            .take(ALIGN_WINDOW)
            .position(|held| held.procedure == plan.procedure)
            .map(|offset| *cursor + offset)?;
        *cursor = at + 1;
        let held = &self.0[at];
        let same = match (&held.owner, owner) {
            (Some(held), Some(now)) => Arc::ptr_eq(held, now),
            (None, None) => held.empty && plan.declarations.is_empty(),
            _ => false,
        };
        same.then(|| Arc::clone(&held.layout))
    }
}

/// The receipts the startup artifact store keeps across requests (shared by every request view of it).
#[derive(Default)]
pub(crate) struct Held {
    layouts: Mutex<Option<Arc<Layouts>>>,
    captured: Mutex<Option<Arc<SymbolTable>>>,
    spellings: Mutex<Option<Arc<SpellingOverlay>>>,
}

type Spellings = [(SymbolId, Arc<[u8]>)];

/// The last request's link spellings overlay: its parent (the captured table), the list it interned, the overlay, and how
/// many entries of the list spell each name the overlay holds itself (names the parent holds are not counted).
struct SpellingOverlay {
    parent: Arc<SymbolTable>,
    spellings: Arc<Vec<(SymbolId, Arc<[u8]>)>>,
    overlay: Arc<SymbolTable>,
    counts: Arc<HashMap<SymbolId, u32>>,
}

/// A list difference larger than this is interned afresh.
const SPELLING_DIFF_LIMIT: usize = 4096;
impl Held {
    pub(crate) fn layouts(&self) -> Option<Arc<Layouts>> {
        self.layouts.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }
    pub(crate) fn keep_layouts(&self, receipts: Vec<LayoutReceipt>) {
        *self.layouts.lock().unwrap_or_else(|error| error.into_inner()) = Some(Arc::new(Layouts(receipts)));
    }

    /// The captured spellings table: the last request's `Arc` when `fresh` answers alike (same parent, same spellings).
    pub(crate) fn captured_symbols(&self, fresh: SymbolTable) -> Arc<SymbolTable> {
        let mut held = self.captured.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = held.as_ref().filter(|previous| previous.same_overlay(&fresh)) {
            dm_profile::detail_note(format_args!("detail startup.receipts.captured_symbols: kept"));
            return Arc::clone(previous);
        }
        dm_profile::detail_note(format_args!(
            "detail startup.receipts.captured_symbols: new ({} local spellings)",
            fresh.local_len()
        ));
        let fresh = Arc::new(fresh);
        *held = Some(Arc::clone(&fresh));
        fresh
    }

    /// The link inventory's spellings interned over `parent`, by difference from the last request's overlay.
    pub(crate) fn spelling_overlay(&self, parent: &Arc<SymbolTable>, spellings: &Spellings) -> Result<Arc<SymbolTable>, String> {
        let held = self.spellings.lock().unwrap_or_else(|error| error.into_inner()).clone();
        let (overlay, kept) = match held.as_ref().filter(|held| Arc::ptr_eq(&held.parent, parent)) {
            Some(held) => match by_difference(held, spellings)? {
                Some(next) => (next, true),
                None => (full(parent, spellings, "difference too large")?, false),
            },
            None => (
                full(parent, spellings, if held.is_some() { "captured table changed" } else { "none held" })?,
                false,
            ),
        };
        if verify_enabled() {
            let fresh = crate::startup::intern_spellings(parent, spellings)?;
            let same = overlay.overlay.same_overlay(&fresh);
            crate::daemon_eprintln!(
                "native startup receipts verify: spelling overlay {} ({} spellings, {} local){}",
                if kept { "by difference" } else { "interned afresh" },
                spellings.len(),
                fresh.local_len(),
                if same { "" } else { " MISMATCH" }
            );
        }
        let table = Arc::clone(&overlay.overlay);
        *self.spellings.lock().unwrap_or_else(|error| error.into_inner()) = Some(Arc::new(overlay));
        Ok(table)
    }
}

/// Every spelling interned afresh, with the counts of the names the overlay holds itself.
fn full(parent: &Arc<SymbolTable>, spellings: &Spellings, reason: &str) -> Result<SpellingOverlay, String> {
    let overlay = crate::startup::intern_spellings(parent, spellings)?;
    let mut counts: HashMap<SymbolId, u32> = HashMap::with_capacity(overlay.local_len());
    for (id, _) in spellings {
        if parent.text(*id).is_none() {
            *counts.entry(*id).or_default() += 1;
        }
    }
    dm_profile::detail_note(format_args!(
        "detail startup.receipts.spellings: interned afresh ({reason}): {} spellings, {} local",
        spellings.len(),
        overlay.local_len()
    ));
    Ok(SpellingOverlay {
        parent: Arc::clone(parent),
        spellings: Arc::new(spellings.to_vec()),
        overlay: Arc::new(overlay),
        counts: Arc::new(counts),
    })
}

/// The held overlay updated by the list's difference (`None`: the difference is too large). The list is compared by its
/// common prefix and suffix; what lies between is removed (counted down, a name dropped at zero) and then interned.
fn by_difference(held: &SpellingOverlay, spellings: &Spellings) -> Result<Option<SpellingOverlay>, String> {
    let old = held.spellings.as_slice();
    let prefix = old.iter().zip(spellings).take_while(|(a, b)| a == b).count();
    if prefix == old.len() && prefix == spellings.len() {
        dm_profile::detail_note(format_args!(
            "detail startup.receipts.spellings: kept ({} spellings, {} local)",
            spellings.len(),
            held.overlay.local_len()
        ));
        return Ok(Some(SpellingOverlay {
            parent: Arc::clone(&held.parent),
            spellings: Arc::clone(&held.spellings),
            overlay: Arc::clone(&held.overlay),
            counts: Arc::clone(&held.counts),
        }));
    }
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(spellings[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let removed = &old[prefix..old.len() - suffix];
    let added = &spellings[prefix..spellings.len() - suffix];
    if removed.len() + added.len() > SPELLING_DIFF_LIMIT {
        return Ok(None);
    }
    let parent = &held.parent;
    let mut overlay = (*held.overlay).clone();
    let mut counts = (*held.counts).clone();
    // Removed first: a name that leaves and comes back is interned against what the fresh table would hold.
    for (id, _) in removed {
        if parent.text(*id).is_some() {
            continue;
        }
        let count = counts.get_mut(id).ok_or("startup receipts: a removed spelling was never counted")?;
        *count -= 1;
        if *count == 0 {
            counts.remove(id);
            overlay.remove_local(*id);
        }
    }
    for (id, bytes) in added {
        crate::startup::intern_spelling(&mut overlay, *id, bytes)?;
        if parent.text(*id).is_none() {
            *counts.entry(*id).or_default() += 1;
        }
    }
    dm_profile::detail_note(format_args!(
        "detail startup.receipts.spellings: by difference ({} spellings, -{} +{}, {} local)",
        spellings.len(),
        removed.len(),
        added.len(),
        overlay.local_len()
    ));
    Ok(Some(SpellingOverlay {
        parent: Arc::clone(parent),
        spellings: Arc::new(spellings.to_vec()),
        overlay: Arc::new(overlay),
        counts: Arc::new(counts),
    }))
}

/// `detail startup.receipts.layouts`: how many layouts were carried (with the verify flag, how many differed).
pub(crate) fn note_layouts(procedures: usize, carried: usize, mismatches: Option<usize>) {
    dm_profile::detail_note(format_args!(
        "detail startup.receipts.layouts: {carried} of {procedures} carried"
    ));
    if let Some(mismatches) = mismatches {
        crate::daemon_eprintln!(
            "native startup receipts verify: layouts {carried} of {procedures} carried, {mismatches} mismatches{}",
            if mismatches > 0 { " MISMATCH" } else { "" }
        );
    }
}
