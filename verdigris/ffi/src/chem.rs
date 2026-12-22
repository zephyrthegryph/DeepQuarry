//! Binds for `vg_chem` (`doc/rewrite/reagents.md` §4): pure, stateless chemistry maths. Nothing is kept between calls, so no entity
//! and no world: DM sends a step's numbers and applies the answer to its holders as it always did.

// The reaction step's argument count is the DM call convention (one parameter per reaction setting); the warning is raised inside
// the bind macro's expansion, where an item-level allow does not reach (ffi/src/heat_regulator.rs).
#![allow(clippy::too_many_arguments)]

use crate::held::{HeldList, HeldRead};
use vg_host::prelude::*;
use eyre::{Result, bail};
use vg_chem::metabolism::{self, Uptake};
use vg_chem::reaction::{self, Reactant, Step};

use crate::arg::num;

/// How far one step of a reaction goes, in reaction units (`vg_chem::reaction::progress`; DM's `calc_reaction_progress()`).
/// `reactants` is a flat list `have, ratio, ...`. The caller still takes `min(limit, progress)`.
/// @dm-signature (limit: num, rate: num, multiplier: num, yield_: num, result_amount: num, product_have: num, min_reaction: num, reactants: list(num)) -> num
#[auxmacros::bind("/proc/chem_reaction_progress")]
fn chem_reaction_progress(
    limit: HostValue,
    rate: HostValue,
    multiplier: HostValue,
    yield_: HostValue,
    result_amount: HostValue,
    product_have: HostValue,
    min_reaction: HostValue,
    reactants: HostValue,
) -> Result<HostValue> {
    let flat = if reactants.is_list() {
        reactants.held_list()?
    } else {
        HeldList::default()
    };
    if flat.len() % 2 != 0 {
        bail!("reactants must hold 2 values per reactant");
    }
    let mut rs = Vec::with_capacity(flat.len() / 2);
    for pair in flat.chunks_exact(2) {
        rs.push(Reactant {
            have: num(&pair[0])?,
            ratio: num(&pair[1])?,
        });
    }
    let step = Step {
        limit: num(&limit)?,
        rate: num(&rate)?,
        multiplier: if multiplier.is_num() {
            num(&multiplier)?
        } else {
            1.0
        },
        yield_: num(&yield_)?,
        result_amount: if result_amount.is_num() {
            num(&result_amount)?
        } else {
            0.0
        },
        product_have: if product_have.is_num() {
            num(&product_have)?
        } else {
            0.0
        },
        min_reaction: num(&min_reaction)?,
    };
    Ok(reaction::progress(&step, &rs).into())
}

/// Values per reagent in and out of [`chem_metabolism_cycle`].
const IN: usize = 7;
/// @dm-define CHEM_CYCLE_OUT
pub const CHEM_CYCLE_OUT: usize = 5;

/// One Life cycle of a metabolism holder (`vg_chem::metabolism::cycle`). `args` is flat, 7 values per reagent:
/// `volume, rate, dose, max_dose, overdose_at, overdose, overdose_mod`. Returns a flat list, 5 per reagent in the same order:
/// `removed, dose, max_dose, overdosing (0/1), overdose_injury`.
/// @dm-signature (args_ref: list(num)) -> list
#[auxmacros::bind("/proc/chem_metabolism_cycle")]
fn chem_metabolism_cycle(args: HostValue) -> Result<HostValue> {
    let flat = args.held_list()?;
    if flat.len() % IN != 0 {
        bail!("args must hold {IN} values per reagent");
    }
    let mut uptakes = Vec::with_capacity(flat.len() / IN);
    for c in flat.chunks_exact(IN) {
        uptakes.push(Uptake {
            volume: num(&c[0])?,
            rate: num(&c[1])?,
            dose: num(&c[2])?,
            max_dose: num(&c[3])?,
            overdose_at: num(&c[4])?,
            overdose: num(&c[5])?,
            overdose_mod: num(&c[6])?,
        });
    }
    let mut out = Vec::with_capacity(uptakes.len() * CHEM_CYCLE_OUT);
    for t in metabolism::cycle(&uptakes) {
        out.push(HostValue::from(t.removed));
        out.push(HostValue::from(t.dose));
        out.push(HostValue::from(t.max_dose));
        out.push(HostValue::from(if t.overdosing { 1.0f32 } else { 0.0 }));
        out.push(HostValue::from(t.overdose_injury));
    }
    Ok(crate::held::hand_list(&out)?)
}

/// The base overdose injury of one uptake (`vg_chem::metabolism::overdose_injury`), for an overdose() called outside a holder's cycle.
/// @dm-signature (removed: num, overdose_mod: num, volume: num, overdose: num) -> num
#[auxmacros::bind("/proc/chem_overdose_injury")]
fn chem_overdose_injury(
    removed: HostValue,
    overdose_mod: HostValue,
    volume: HostValue,
    overdose: HostValue,
) -> Result<HostValue> {
    let od = num(&overdose)?;
    if od <= 0.0 {
        return Ok(0.0f32.into());
    }
    Ok(metabolism::overdose_injury(num(&removed)?, num(&overdose_mod)?, num(&volume)?, od).into())
}
