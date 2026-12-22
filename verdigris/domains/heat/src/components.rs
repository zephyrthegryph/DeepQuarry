//! Heat's component declarations (`rust_architecture.md` §6, §8.5):
//! `#[vg::component]` structs, worker-owned (the driver's frame pool steps
//! them, like the solid field) -- plain numeric fields only, so the macro
//! generates the whole FFI/watch surface and every field is watchable by
//! DM the same way an APC's channels are.
//!
//! [`HeatBody`] stores its energy (the additive, conserved quantity) and an
//! optional phase plateau; its temperature is a computed read-only field
//! (`energy` divided through [`vg_core::thermo::phase_temperature`]), never
//! itself a stored number, so it can never drift out of sync with the
//! energy the conservation ledger tracks. A body's exchange targets are not
//! fields of the body at all (`rust_architecture.md` step 4, decision (a)):
//! each is its own small entity, [`SolidCoupling`], [`BodyCoupling`] or
//! [`GasCoupling`], naming the body it belongs to through [`LinksTo`] and
//! (for [`BodyCoupling`]) the body it exchanges with through
//! [`vg_core::query::LinksTo2`] -- exactly the many-to-one shape
//! `crate::components::HeatBody`'s doc borrows from step 3's
//! `SmesInputTerminal`, just with two links instead of one.
//!
//! [`MobHeat`] is [`crate::mob`]'s existing flux-integrator body, ported
//! onto the component macro unchanged in shape (its `step`/`MobHeatFlux`
//! law already matched this file's target, `rust_architecture.md` §8.5).
//! [`Regulator`] is [`vg_core::thermo::Regulator`]'s settings, flattened.

use vg_core::query::LinksTo2;
use vg_core::thermo::RegulatorMode;
use vg_core::vg;

/// A coupling's target kind, packed as `u8` in [`GasCoupling`].
pub mod gas_kind {
    /// The turf air at a grid cell (the coupling's `target` is a `CellId`).
    pub const TURF: u8 = 0;
    /// A gas mixture by arena id (a pipe network, a tank, a canister).
    pub const MIXTURE: u8 = 1;
    /// The gas of the pipe region a pipe port (entity) is in (the coupling's `target` is the port's packed entity id).
    /// A pipeline's persistent coupling: it names a port, not a region, so it follows the region the port is in through
    /// every merge and split.
    pub const PIPE_PORT: u8 = 2;
    /// Set in a [`GasCoupling::probe_key`] that names a pipe port rather than an arena mixture.
    pub const PORT_KEY: u32 = 0x8000_0000;
}

/// A heat body: an object, machine or container's node
/// (`temperature.md` §2.2). Its exchange targets are separate
/// [`SolidCoupling`]/[`BodyCoupling`]/[`GasCoupling`] entities naming it.
#[vg::component(domain = heat, kind = 1, dm = "/atom/movable/vg_heat_body", owner = worker, computed = [temperature: "K"])]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct HeatBody {
    /// J/K.
    #[vg(config, unit = "J/K", range = 0.0001..=1000000000000.0, default = 1.0, on_invalid = clamp)]
    pub capacity: f64,
    /// J, the conserved quantity (`rust_architecture.md` §4.9): shares the
    /// `heat_energy` total with [`crate::solid::SolidHeat`]'s own cells, so
    /// one `World::conserve("heat_energy", ..)` check covers both.
    #[vg(state, unit = "J", conserve = "heat_energy")]
    pub energy: f64,
    /// W in effect; negative is a sink.
    #[vg(config, unit = "W", range = -1000000000.0..=1000000000.0, default = 0.0, on_invalid = clamp)]
    pub power: f64,
    /// The phase plateau's temperature, K (0: no phase -- an ordinary
    /// sensible-heat body).
    #[vg(config, unit = "K", range = 0.0..=1000000.0, default = 0.0, on_invalid = clamp)]
    pub phase_temperature: f64,
    /// Latent heat of the phase plateau, J (ignored when
    /// `phase_temperature` is 0).
    #[vg(config, unit = "J", range = 0.0..=1000000000000.0, default = 0.0, on_invalid = clamp)]
    pub phase_latent: f64,
    /// Never released at equilibrium (a machine's interior); DM's own
    /// authority, read by the release bind, not by a law.
    #[vg(config, default = false)]
    pub keep: bool,
    /// Energy that left through the coupling marked `slot == 0` in the last
    /// step, J (positive: out of the body) -- for thermoelectric
    /// conversion, `body.rs::Body::flow` ported verbatim.
    #[vg(state, unit = "J", default = 0.0)]
    pub flow: f64,
    /// Following the exact analytic relaxation solution against slot 0's
    /// environment (`body.rs`'s `state::RELAX`) instead of being stepped
    /// every frame: `energy` holds the anchor value from `since`, not the
    /// current one -- read it through `crate::laws`'s relax model (or the
    /// `heat_body_temperature` bind), not this computed `temperature`
    /// field directly, while this is set.
    #[vg(state, default = false)]
    pub relax: bool,
    /// Anchor time of the analytic model, s.
    #[vg(state, default = 0.0)]
    pub since: f64,
    /// Environment temperature at the anchor, K.
    #[vg(state, unit = "K", default = 0.0)]
    pub ambient: f64,
}

impl HeatBody {
    /// The body's own [`vg_core::thermo::Phase`].
    pub fn phase(&self) -> vg_core::thermo::Phase {
        #[allow(clippy::cast_possible_truncation)]
        vg_core::thermo::Phase { temperature: self.phase_temperature as f32, latent: self.phase_latent as f32 }
    }

    /// The computed `temperature` readout DM watches and reads, K.
    #[allow(clippy::cast_possible_truncation)]
    pub fn temperature(&self) -> f64 {
        f64::from(vg_core::thermo::phase_temperature(self.energy as f32, self.capacity as f32, self.phase()))
    }
}

/// A body's coupling to a turf solid cell: its own entity, naming the body
/// through [`LinksTo`] and the target cell directly (a `CellId`, not
/// another entity -- read through `vg_core::query::Foreign<SolidCoupling,
/// vg_core::field::law::Cell<crate::solid::SolidHeat>>`).
#[vg::component(domain = heat, kind = 2, dm = "/atom/movable/vg_heat_solid_coupling", owner = worker, links = [body, cell])]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct SolidCoupling {
    #[vg(config, default = 0)]
    pub body: u32,
    #[vg(config, default = 0)]
    pub cell: u32,
    #[vg(config, unit = "W/K", range = 0.0..=1000000000.0, default = 0.0, on_invalid = clamp)]
    pub conductance: f64,
    /// 0 or 1 (`crate::components::HeatBody::flow`'s slot, DM's
    /// `heat_body_couple` slot argument): only slot 0 updates the body's
    /// `flow` readout.
    #[vg(config, default = 0)]
    pub slot: u8,
}

/// [`SolidCoupling::cell`] doubles as the field-cell join key: `Foreign`
/// resolves through [`LinksTo::linked_index`], so the solid target reuses
/// the same trait as the body link would if it named another entity. A
/// coupling's *body* link is the primary [`LinksTo`]; the field cell is
/// reached from the same row through [`LinksTo2`] instead, so a law can
/// join both sides of the edge in one anchor.
/// A body's coupling to another body (a container's interior): its own
/// entity, naming the owning body through [`LinksTo`] and the other body
/// through [`LinksTo2`].
#[vg::component(domain = heat, kind = 3, dm = "/atom/movable/vg_heat_body_coupling", owner = worker, links = [body, other])]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct BodyCoupling {
    #[vg(config, default = 0)]
    pub body: u32,
    #[vg(config, default = 0)]
    pub other: u32,
    #[vg(config, unit = "W/K", range = 0.0..=1000000000.0, default = 0.0, on_invalid = clamp)]
    pub conductance: f64,
    #[vg(config, default = 0)]
    pub slot: u8,
}

/// A body's coupling to a gas (turf air or a mixture by arena id): its own
/// entity, naming the owning body through [`LinksTo`]. Gas is not yet a
/// [`vg_core::field::FieldKind`] (`rust_architecture.md` step 6), so this
/// coupling's law reaches it through `crate::couple::GasExchange` (a
/// `Global` resource) instead of a `Foreign`/`Foreign2` join; it is deleted
/// in step 6 once `TurfGas` lands and the edge becomes field↔field.
#[vg::component(domain = heat, kind = 4, dm = "/atom/movable/vg_heat_gas_coupling", owner = worker, links = [body])]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct GasCoupling {
    #[vg(config, default = 0)]
    pub body: u32,
    /// `gas_kind::TURF` or `gas_kind::MIXTURE`.
    #[vg(config, default = 0)]
    pub kind: u8,
    /// A `CellId` (turf) or an arena mixture id.
    #[vg(config, default = 0)]
    pub target: u32,
    #[vg(config, unit = "W/K", range = 0.0..=1000000000.0, default = 0.0, on_invalid = clamp)]
    pub conductance: f64,
    #[vg(config, default = 0)]
    pub slot: u8,
}

/// The turf cell a turf-air coupling exchanges with (a mixture target has
/// none: only turf gas is a field).
impl LinksTo2 for GasCoupling {
    fn linked_index2(&self) -> Option<u32> {
        (self.kind == gas_kind::TURF).then_some(self.target)
    }
}

impl GasCoupling {
    /// The key this coupling's gas is probed and heated under ([`crate::laws::MixtureProbes`]): its mixture id, or its
    /// port's packed entity id with [`gas_kind::PORT_KEY`] set.
    #[must_use]
    pub fn probe_key(&self) -> u32 {
        if self.kind == gas_kind::PIPE_PORT { gas_kind::PORT_KEY | self.target } else { self.target }
    }

    /// The conductance (W/K) at which a contact between a gas of `gas_capacity` J/K and something of
    /// `other_capacity` J/K exchanges `fraction` (0..1) of their temperature difference over `dt` seconds
    /// (`fraction` of one or more: they equalize). What a caller that thinks in shares per exchange (a pipe's
    /// thermal conductivity) declares as a coupling.
    #[must_use]
    pub fn conductance_for_fraction(fraction: f64, gas_capacity: f32, other_capacity: f32, dt: f32) -> f64 {
        let inv = 1.0 / f64::from(gas_capacity.max(f32::MIN_POSITIVE)) + 1.0 / f64::from(other_capacity.max(f32::MIN_POSITIVE));
        if fraction >= 1.0 {
            return f64::INFINITY;
        }
        if fraction <= 0.0 || dt <= 0.0 {
            return 0.0;
        }
        -(1.0 - fraction).ln() / (inv * f64::from(dt))
    }

    /// The joules this coupling moves from the gas side `(K, J/K)` to the other side `(K, J/K)` over `dt` seconds
    /// (negative: the gas gains): the exact pair exchange every gas-side coupling makes, the one kernel behind
    /// [`crate::laws::BodyGasExchange`] and a pipe's contact with its surroundings.
    #[must_use]
    pub fn exchange(&self, gas: (f32, f32), other: (f32, f32), dt: f32) -> f32 {
        #[allow(clippy::cast_possible_truncation)]
        vg_core::thermo::pair_exchange_f32(gas.0, gas.1, other.0, other.1, self.conductance as f32, dt)
    }
}

/// A thermal regulator (a heat pump/resistive heater): [`Regulator`]'s
/// settings, flattened onto plain numeric fields
/// (`vg_core::thermo::Regulator`, `rust_architecture.md` §6, §8.5). Couples
/// a controlled [`HeatBody`] to another one through the same [`LinksTo`]/
/// [`LinksTo2`] shape as [`BodyCoupling`].
#[vg::component(domain = heat, kind = 5, dm = "/atom/movable/vg_heat_regulator", owner = worker, links = [controlled, other])]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct Regulator {
    #[vg(config, default = 0)]
    pub controlled: u32,
    #[vg(config, default = 0)]
    pub other: u32,
    #[vg(config, unit = "K", range = 0.0..=1000000.0, default = 293.15, on_invalid = clamp)]
    pub target: f64,
    #[vg(config, unit = "W", range = 0.0..=1000000000.0, default = 0.0, on_invalid = clamp)]
    pub max_power: f64,
    /// `RegulatorMode` packed: 0 heat, 1 cool, 2 both.
    #[vg(config, default = 2)]
    pub mode: u8,
    #[vg(config, range = 0.0..=1.0, default = 0.5, on_invalid = clamp)]
    pub carnot_fraction: f64,
    #[vg(config, range = 1.0..=1000.0, default = 10.0, on_invalid = clamp)]
    pub max_cop: f64,
    #[vg(config, default = true)]
    pub resistive_heating: bool,
    #[vg(config, unit = "K", range = 0.0..=100.0, default = 0.05, on_invalid = clamp)]
    pub deadband: f64,
}

impl Regulator {
    #[allow(clippy::cast_possible_truncation)]
    pub fn settings(&self) -> vg_core::thermo::Regulator {
        vg_core::thermo::Regulator {
            target: self.target as f32,
            max_power: self.max_power as f32,
            mode: match self.mode {
                0 => RegulatorMode::Heat,
                1 => RegulatorMode::Cool,
                _ => RegulatorMode::Both,
            },
            carnot_fraction: self.carnot_fraction as f32,
            max_cop: self.max_cop as f32,
            resistive_heating: self.resistive_heating,
            deadband: self.deadband as f32,
        }
    }
}

#[cfg(test)]
mod gas_coupling_tests {
    use super::*;

    fn coupling(conductance: f64) -> GasCoupling {
        GasCoupling { body: 0, kind: gas_kind::MIXTURE, target: 0, conductance, slot: 1 }
    }

    #[test]
    fn a_declared_share_moves_that_share_of_the_series_difference() {
        // 70 L of hot gas (200 J/K at 600 K) against a 1000 J/K wall at 300 K: a share of 0.5 moves half of
        // dT * series capacity.
        let (gas, other) = ((600.0_f32, 200.0_f32), (300.0_f32, 1000.0_f32));
        let g = GasCoupling::conductance_for_fraction(0.5, gas.1, other.1, 1.0);
        let moved = coupling(g).exchange(gas, other, 1.0);
        let series = 200.0 * 1000.0 / 1200.0;
        let expected = 0.5 * 300.0 * series;
        assert!((moved - expected as f32).abs() < 1.0, "{moved} vs {expected}");
    }

    #[test]
    fn a_whole_share_equalizes_and_none_moves_nothing() {
        let (gas, other) = ((500.0_f32, 100.0_f32), (300.0_f32, 100.0_f32));
        let g = GasCoupling::conductance_for_fraction(1.0, gas.1, other.1, 1.0);
        let moved = coupling(g).exchange(gas, other, 1.0);
        assert!((moved - 100.0 * 100.0).abs() < 1.0, "half the 200 K gap at 100 J/K each: {moved}");
        assert_eq!(GasCoupling::conductance_for_fraction(0.0, gas.1, other.1, 1.0), 0.0);
        assert_eq!(coupling(0.0).exchange(gas, other, 1.0), 0.0);
    }

    #[test]
    fn a_cold_gas_gains() {
        let (gas, other) = ((250.0_f32, 100.0_f32), (300.0_f32, 1000.0_f32));
        let g = GasCoupling::conductance_for_fraction(0.25, gas.1, other.1, 0.5);
        assert!(coupling(g).exchange(gas, other, 0.5) < 0.0);
    }
}
