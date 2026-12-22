// FluffStation LINDA turf glue: the previous build of this file existed because
// /turf/simulated didn't inherit from /turf/open and had to be hand-bridged
// for air persistence + hotspots. That bridge has been replaced by a
// `parent_type = /turf/open` declaration on /turf/simulated (code/game/turfs/
// simulated.dm) and /turf/space (code/game/turfs/space/space.dm), so the
// turf atmos glue now runs on simulated turfs the same as it does on
// /turf/open subtypes in /tg/.
//
// What's left in this file:
//  - the auxmos turf-processing FFI routes (the SSair.fire() driver and the
//    per-turf register hook).
//  - the FLUFF-side lingering-fire procs (not provided by the reparent).

// === auxmos turf-processing FFI routes ===
// Gas args never appear here (these are turf/SSair hooks, not gas ops), so no
// "[gas_type]" stringification is needed. Every route calls a generated vg_* proc
// (code/__defines/verdigris/_bindings.dm); pure passthroughs were deleted in
// favour of calling vg_* directly.

/// Diagnostic/test query: whether this turf's gas is still moving (an open
/// edge to a neighbour is not settled).
/turf/proc/auxmos_is_atmos_active() as num
	return vg_turf_active_hook(src)

/// Gas revision (bumped whenever the turf's gas changes), used by sensors to
/// avoid rescanning unchanged air.
/turf/proc/air_revision() as num
	return vg_hook_air_revision(src)

/// Registers / refreshes (flag >= 0) or removes (flag < 0) this turf's gas in the
/// Rust gas field and publishes its air-block mask (AIR_BLOCK_KEEP keeps the one
/// Rust has). On first registration the turf's air datum moves into its field
/// cell (the datum becomes a handle to the cell). Rust reads blocks_air, air,
/// immutable_atmos, planetary_atmos and initial_gas_mix.
///
/// Base /turf is a NO-OP: only /turf/open carries an `air` var, and the Rust
/// register reads `air._extools_pointer_gasmixture` when blocks_air == 0.
/// Non-open turfs (which have blocks_air == 0
/// but no `air` var) would make that read raise a runtime. Gate the FFI to open
/// turfs.
/turf/proc/update_air_ref(flag as num, mask = AIR_BLOCK_KEEP as num) as null
	return

/turf/open/update_air_ref(flag as num, mask = AIR_BLOCK_KEEP as num)
	// Walls (blocks_air) are fine: Rust short-circuits on blocks_air before
	// reading air. Only skip registering an airless tile that doesn't block air;
	// always let the unregister (flag < 0) path through.
	if(flag >= 0 && !blocks_air && isnull(turf_air()))
		return
	// Register with SIMULATION_ANY so the Rust FDM processes this turf; the
	// negative unregister flag passes straight through.
	. = vg_hook_register_turf(src, flag >= 0 ? SIMULATION_ANY : flag, mask)
	// The heat field takes the turf's current thermal values either way (a
	// turf change re-registers; the new cell keeps the old temperature).
	update_heat_cell()

/// Bulk arena registration: one FFI entry for a whole assoc list of turf ->
/// air-block mask. Callers MUST pre-filter with the rule
/// /turf/open/update_air_ref applies (skip !blocks_air && isnull(air)) or the
/// Rust side errors reading their air var.
/proc/auxmos_register_turfs_bulk(list/turf_masks /*: list(/turf/open = null|num) */) as null
	return vg_hook_register_turfs_bulk(turf_masks, SIMULATION_ANY)

// === FLUFF lingering-fire bridge ===
//
// Several FLUFF atmos callers expect /turf/proc/lingering_fire,
// /turf/proc/feed_lingering_fire, and /turf/proc/create_fire. /turf/open
// doesn't supply these; provide them in terms of LINDA's hotspot model so
// FLUFF-originated igniters/candles/cigs/runes/etc. light fires on
// /turf/open subtypes (which now include /turf/simulated and /turf/space).

/turf/open/lingering_fire()
	return active_hotspot

/turf/open/feed_lingering_fire(intensity = 1 as num)
	var/temp = T0C + 300 * max(0.1, intensity)
	hotspot_expose(temp, CELL_VOLUME * 0.5, soh = TRUE)
	SSair.add_to_active(src)

/turf/open/create_fire(temp = T0C + 300 as num)
	hotspot_expose(temp, CELL_VOLUME, soh = FALSE)
	SSair.add_to_active(src)
