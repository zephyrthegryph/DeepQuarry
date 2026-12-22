//! DM retains ownership of transformation declarations and surface effects.
//! The worker receives only validated substance ids and numeric thresholds.
use super::mix;
use crate::arg::{finite, number_list, whole};
use crate::held::HeldRead;
use eyre::{Result, bail, eyre};
use vg_gas::gate::{self, Requirement};
use vg_gas::phase::{Outcome, Program, Recipe};
use vg_host::prelude::*;

fn terms(list: &HostValue) -> Result<Vec<(usize, f32)>> {
    let flat = list.held_list()?;
    if flat.len() % 2 != 0 {
        bail!("Gas rule needs species/quantity pairs");
    }
    flat.chunks_exact(2)
        .map(|pair| {
            let id = gate::gas_idx_from_value(pair[0].get_number()?)?;
            let amount = finite(&pair[1], "gas rule quantity")?;
            if amount < 0.0 {
                bail!("Negative gas requirement");
            }
            Ok((id, amount))
        })
        .collect()
}

/// Register the sparse worker wake index and any declarative phase rules.
/// @dm-signature (rules: list(list(num|list(num))), phases: list(list(num|list(num)))) -> num
#[auxmacros::bind("/proc/install_gas_rules")]
fn install_gas_rules(rules: HostValue, phases: HostValue) -> Result<HostValue> {
    let mut requirements = Vec::new();
    for rule in rules.held_list()? {
        let row = rule.held_list()?;
        if row.len() != 3 {
            bail!("Invalid gas wake record");
        }
        let gases = terms(&row[2])?;
        if gases.is_empty() {
            continue;
        }
        requirements.push(Requirement {
            id: requirements.len() as u64,
            min_temp: (!row[0].is_null())
                .then(|| finite(&row[0], "minimum temperature"))
                .transpose()?,
            max_temp: (!row[1].is_null())
                .then(|| finite(&row[1], "maximum temperature"))
                .transpose()?,
            gases,
            ..Requirement::default()
        });
    }
    let mut recipes = Vec::new();
    for phase in phases.held_list()? {
        let row = phase.held_list()?;
        if row.len() != 7 {
            bail!("Invalid gas phase record");
        }
        recipes.push(Recipe {
            outcome: match whole(&row[0], "phase outcome")? {
                1 => Outcome::Reaction,
                2 => Outcome::Condensation,
                3 => Outcome::Evaporation,
                4 => Outcome::Deposition,
                _ => return Err(eyre!("Unrecognized phase outcome")),
            },
            inputs: terms(&row[1])?,
            outputs: terms(&row[2])?,
            min_temp: finite(&row[3], "minimum temperature")?,
            max_temp: finite(&row[4], "maximum temperature")?,
            fraction: finite(&row[5], "reacted fraction")?,
            heat: finite(&row[6], "reaction heat")?,
        });
    }
    let mut table = gate::current().ok_or_else(|| eyre!("Register gases before reactions"))?;
    let g = std::sync::Arc::make_mut(&mut table);
    g.phases = Program::compile(recipes, &g.gases, &mut requirements).map_err(|e| eyre!(e))?;
    g.reactions = requirements;
    gate::install(std::sync::Arc::unwrap_or_clone(table));
    Ok(true.into())
}

/// Rows: one-based recipe, event kind, reaction extent, initial kelvin.
/// @dm-signature (mixture: /datum/gas_mixture, surface: num) -> list
#[auxmacros::bind("/proc/apply_gas_phases")]
fn apply_gas_phases(mixture: HostValue, surface: HostValue) -> Result<HostValue> {
    let surface = surface.get_number()? != 0.0;
    let events = mix::with_mix_mut(&mixture, |m| Ok(gate::with(|g| g.phases.apply(m, surface))))?;
    if events.is_empty() {
        return Ok(HostValue::null());
    }
    let mut values = Vec::with_capacity(events.len() * 4);
    for event in events {
        crate::heat_net::book_reaction(event.applied);
        values.extend_from_slice(&[
            (event.recipe + 1) as f32,
            event.outcome as u8 as f32,
            event.extent,
            event.kelvin,
        ]);
    }
    number_list(&values)
}
