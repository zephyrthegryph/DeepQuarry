/turf
	// thermal_conductivity and heat_capacity are already declared on
	// FLUFF's /turf (code/game/turfs/turf.dm:30-31) with values 0.05 and 1.
	// LINDA wanted heat_capacity = INFINITY (opt-in heating); FLUFF defaults
	// matter (most turfs are heat-able). Don't redeclare — runtime will use
	// FLUFF's value (1) for all turfs, which means turfs CAN be heated by gas.
	// This is closer to /tg/'s opt-OUT behavior anyway.

	/**
	 * used for mapping and for breathing while in walls (because that's a thing that needs to be accounted for...)
	 * string parsed by /datum/gas/proc/copy_from_turf
	 * approximation of MOLES_O2STANDARD and MOLES_N2STANDARD pending byond allowing constant expressions to be embedded in constant strings
	 * If someone will place 0 of some gas there, SHIT WILL BREAK. Do not do that.
	**/
	var/initial_gas_mix = OPENTURF_DEFAULT_ATMOS as text

/turf/open
	//used for spacewind
	///Pressure difference between two turfs
	var/pressure_difference = 0 as num
	///Where the difference come from (from higher pressure to lower pressure)
	var/pressure_direction = 0 as num
	///Our gas mix
	var/datum/gas_mixture/_air

	///If there is an active hotspot on us store a reference to it here
	var/obj/effect/hotspot/active_hotspot
	/// air will slowly revert to initial_gas_mix
	var/planetary_atmos = FALSE as num
	/// The gas mixture is a constant source or sink and cannot be changed by diffusion.
	var/immutable_atmos = FALSE as num

	///gas IDs of current active gas overlays
	var/list/atmos_overlay_types //: list(/obj/effect/overlay/gas)
	/// Independent of floor and fixture lights. Exists only for a visible luminous cloud.
	var/obj/effect/abstract/gas_light/gas_light
	///the cooldown on playing a fire starting sound each time a tile is ignited
	COOLDOWN_DECLARE(fire_puff_cooldown)
	#ifdef TRACK_MAX_SHARE
	var/max_share = 0
	#endif

CAPABILITIES(/turf/open)
	owns_one(nameof(gas_light), /obj/effect/abstract/gas_light)
	owns_one(nameof(active_hotspot), /obj/effect/hotspot)
	owns_one(nameof(_air), /datum/gas_mixture)
	// The Rust arena registration of a turf made after the map loaded (the map's turfs register in one call, setup_allturfs()).
	setup(PROC_REF(open_air_start), mapload = TRUE)

/// A turf made after the map loaded joins the Rust air arena. It makes no mixture: its cell takes its gas from its air
/// template, and the datum is made when something first reads the air (turf_air()).
/turf/open/proc/open_air_start(mapload as num) as num
	PRIVATE_PROC(TRUE)
	// A turf made in play (ChangeTurf: a breach, a floor built over space) tells the heat-exchanging pipes standing on it whether they now lie on
	// space; a map-loaded pipe takes it from its place when it is made (its in_space preset).
	if(!mapload)
		var/now_space = istype(src, /turf/space)
		FOR_CONTENTS(var/obj/machinery/atmospherics/pipe/simple/heat_exchanging/pipe, src)
			pipe.set_in_space(now_space)
	// The space of a level made while the round runs is already in the arena: the level registered whole when it was made
	// (/world/proc/increment_max_z(), SSair.register_level_turfs()), so its map-loaded vacuum makes no call of its own.
	if(mapload && immutable_atmos && GLOB.air_bulk_levels["[z]"])
		return INITIALIZE_HINT_NORMAL
	register_open_air()
	return INITIALIZE_HINT_NORMAL

/// Base turfs make nothing ahead of a read: the air is made when it is first read (turf_air()).
/turf/proc/settle_air() as null
	return

/// The turf's gas mixture, made the first time something reads it. Null for a turf that blocks air. A turf registered
/// in the Rust arena already holds its gas there (from its air template, air_template()): the new datum is bound to
/// that cell. Read before registration, the datum is a copy of the template, and registration moves it into the cell.
PROC_SUMMARY(/turf/open/proc/turf_air, reads = list(nameof(_air), nameof(blocks_air))) // the air datum, made on first read; its gas is Rust's
/turf/open/proc/turf_air() as /datum/gas_mixture
	if(_air || blocks_air)
		return _air
	if(immutable_atmos)
		_air = shared_immutable_air() // ALLOW(ownership): the round-long immutable vacuum shared by every space/transit turf, held by the static cache; never owned or deleted by a turf
		return _air
	if(OP_PURE_ACTIVE)
		// Read inside a condition or an output, which never write: a handle to the turf's cell that the turf does not keep
		// (a handle has no arena slot of its own, so dropping it frees nothing), or before the turf is in the arena its
		// template, read-only. The next read outside such a context makes the turf's own.
		var/datum/gas_mixture/handle = new /datum/gas_mixture/turf()
		if(vg_hook_bind_turf_air(src, handle))
			return handle
		vg_unregister_gasmixture_hook(handle)
		return air_template()
	var/datum/gas_mixture/made = create_gas_mixture()
	if(!SSair.initialized)
		GLOB.early_air_made++
	else
		vg_hook_bind_turf_air(src, made)
	rel_set(src, nameof(_air), made)
	return _air

/// The one immutable mixture every turf with this gas string shares (space, transit). The cache holds it for the round.
/turf/open/proc/shared_immutable_air() as /datum/gas_mixture
	var/static/list/immutable_air /*: list(text = /datum/gas_mixture) */ = list()
	. = immutable_air[initial_gas_mix]
	if(!.)
		var/datum/gas_mixture/fresh = SSair.parse_gas_string(initial_gas_mix, /datum/gas_mixture/immutable/space)
		immutable_air[initial_gas_mix] = fresh
		. = fresh

/// The mixture whose gas this turf's Rust cell starts with when the turf has no datum yet (the Rust core asks, once per
/// turf type, gas string and temperature). Shared and round-long: never a turf's own. A planetary turf's gas string gets
/// its planetary reservoir here.
PROC_SUMMARY(/turf/open/proc/air_template) // a round-long template per turf type, gas string and temperature: nothing that reads it can see it change
/turf/open/proc/air_template() as /datum/gas_mixture
	var/static/list/templates /*: list(text = /datum/gas_mixture) */ = list()
	var/key = "[type]|[initial_gas_mix]|[initial_temperature]"
	. = templates[key]
	if(.)
		return
	var/datum/gas_mixture/fresh = immutable_atmos ? shared_immutable_air() : create_gas_mixture()
	templates[key] = fresh
	. = fresh
	if(planetary_atmos && !SSair.planetary[initial_gas_mix])
		var/datum/gas_mixture/immutable/planetary/mix = new
		mix.parse_string_immutable(initial_gas_mix)
		SSair.planetary[initial_gas_mix] = mix

/// The z-level being made right now while the atmos core runs (/world/proc/increment_max_z()), whose turfs register in one call after; 0 otherwise.
GLOBAL_VAR_INIT(air_level_registering, 0) //: num|null
/// The z-levels ("[z]" -> TRUE) the atmos core registered whole when they were made while the round ran.
GLOBAL_LIST_EMPTY(air_bulk_levels) //: list(text = num)
/// Turfs that joined the arena one at a time (register_open_air()) since boot: the cost the level and map registrations save.
GLOBAL_VAR_INIT(air_turfs_registered_alone, 0) //: num|null

/// After the turf is initialized: join the Rust air arena when SSair is already running.
/turf/open/proc/register_open_air() as null
	PRIVATE_PROC(TRUE)
	// Register this turf's air ref in the Rust arena. During roundstart mapload
	// SSair isn't initialised yet — SSair.setup_allturfs registers every
	// turf then. For turfs created AFTER SSair init (ChangeTurf, runtime spawns)
	// we register here, with the air-block mask of whatever is already on the
	// turf, so Rust builds its adjacency.
	if(SSair.initialized && GLOB.air_level_registering != z) // a level being made registers whole after (SSair.register_level_turfs())
		GLOB.air_turfs_registered_alone++
		// Immutable air (space, transit): the atmos core reads the cell, mask and heat values off the turf in one call; a turf
		// holding an object that decides air passage in a proc, or with init_air off, takes the DM path.
		if(immutable_atmos && vg_hook_register_one_turf(src) == 1)
			return
		update_air_ref(0, air_block_mask())

/// Phase 1 (unbind): its fire goes out first (it cools the air it sits in),
/// then the turf leaves the Rust air arena (Rust drops its
/// adjacency and wakes the turfs that shared air with it; a ChangeTurf
/// successor registers itself in Initialize), and its own air handle goes.
/// Shared immutable air (vacuum, planetary mixes) is only let go.
/turf/open/lifecycle_unbind()
	. = ..()
	// Inside the turf edit batch (a level's teardown, a shuttle move) the parts are timed (GLOB.turf_unbind_ms): what a native bulk unbind
	// of a whole level would save is the arena and mixture parts (doc/rewrite/proposals/generated_station_regions.md, phase 4).
	var/timed = GLOB.turf_move_open
	var/at = timed ? TICK_USAGE_REAL : 0
	rel_clear(src, nameof(active_hotspot))
	if(timed)
		at = turf_unbind_part("hotspot", at)
	SSair?.remove_from_active(src)
	if(timed)
		at = turf_unbind_part("arena", at)
	if(immutable_atmos)
		rel_take(src, nameof(_air))
	else
		rel_clear(src, nameof(_air))
	if(timed)
		turf_unbind_part(immutable_atmos ? "shared air" : "mixture", at)

/// An open turf's unbind by part while the turf edit batch is open, ms summed: "hotspot" (its fire), "arena" (leaving the Rust air arena),
/// "mixture" (its own gas mixture's destroy), "shared air" (letting go of shared immutable air). A teardown logs it once per level.
GLOBAL_LIST_EMPTY(turf_unbind_ms) //: list(text = num)

/// Charges the time since `since` (a TICK_USAGE_REAL reading) to the unbind part `part` and returns the reading it took.
/proc/turf_unbind_part(part as text, since as num) as num
	var/now = TICK_USAGE_REAL
	GLOB.turf_unbind_ms[part] += TICK_DELTA_TO_MS(now - since)
	return now

/////////////////GAS MIXTURE PROCS///////////////////

///Copies all gas info from the turf into a new gas_mixture, along with our temperature
///Returns the created gas_mixture
/turf/proc/create_gas_mixture() as /datum/gas_mixture
	// Air template as type-table data (doc/rewrite/init_and_turfs.md sec 3.1): a turf whose gas
	// string and temperature are its type's copies one mixture built once per type, instead of
	// building a "[string]-[type]" cache key and re-checking the temperature per turf.
	if(initial_gas_mix == initial(initial_gas_mix) && initial_temperature == initial(initial_temperature))
		var/static/list/air_templates /*: list(path = /datum/gas_mixture) */ = list()
		var/datum/gas_mixture/template = air_templates[type]
		if(!template)
			template = build_gas_mixture()
			air_templates[type] = template
		return template.copy()
	return build_gas_mixture()

/// A fresh mixture from the turf's gas string and temperature.
/turf/proc/build_gas_mixture() as /datum/gas_mixture
	PRIVATE_PROC(TRUE)
	var/datum/gas_mixture/mix = SSair.parse_gas_string(initial_gas_mix, /datum/gas_mixture/turf)

	//acounts for changes in temperature: the seed, once
	var/turf/parent /*: path /turf */ = parent_type
	if(initial_temperature != initial(initial_temperature) || initial_temperature != initial(parent.initial_temperature))
		heat_set(mix, initial_temperature) // arena-backed write (no DM mirror under the opaque-handle model)

	return mix

/turf/open/assume_air(datum/gas_mixture/giver) //use this for machines to adjust air
	var/datum/gas_mixture/air = turf_air()
	if(!giver || !air)
		return FALSE
	air.merge(giver)
	update_visuals()
	// air_update_turf now (re)pushes arena adjacency both directions even with
	// update=FALSE, so a turf that just received gas has live neighbour edges and
	// auxmos will spread the gas out (critical on runtime-built turfs whose edges
	// were never pushed). No need for the expensive update=TRUE geometry rescan.
	air_update_turf(FALSE, FALSE)
	return TRUE

/turf/open/remove_air(amount as num)
	var/datum/gas_mixture/ours = return_air()
	var/datum/gas_mixture/removed = ours.remove(amount)
	update_visuals()
	air_update_turf(FALSE, FALSE)
	return removed

/turf/return_air()
	RETURN_TYPE(/datum/gas_mixture)
	var/static/datum/gas_mixture/immutable/space/vacuum
	if(!vacuum)
		vacuum = new
	return vacuum

/turf/open/return_air()
	RETURN_TYPE(/datum/gas_mixture)
	// After the /turf/simulated → /turf/open reparent, walls / dense / vacuum tiles
	// are /turf/open subtypes with air = null. Stock /tg/ never hits this (walls are
	// a separate /turf/closed type with no return_air), so its ~260 return_air()
	// callers assume a non-null mixture and deref it directly — every one of them is
	// a latent null-crash on an airless tile (the external dock airlock sensors hit
	// it every tick). Fall back to the base turf's non-null empty (vacuum) mixture
	// for airless tiles instead of returning null: consumers read 0-pressure vacuum,
	// which is the correct answer for a wall/space tile, rather than runtiming. The
	// atmos hot path (share/process_cell) uses .air directly and is unaffected.
	// A read before SSair registers the turfs makes the turf's own mixture (a copy of its template); registration moves that
	// datum into its field cell, so the reading is the same either side of it. The count is logged when the turfs register.
	if(!SSair.initialized)
		GLOB.early_air_reads++
	return turf_air() || ..()

// /turf/proc/archive + /turf/open/archive removed — turf FDM archiving is Rust-side
// now (auxmos snapshots inside process_turfs). temperature_archived is still
// declared on /turf for legacy readers but is no longer maintained by an archive
// pass; nothing in the (deleted) DM turf engine reads it anymore.

/////////////////////////GAS OVERLAYS//////////////////////////////

/**
 * Recompute this turf's gas overlays from its (arena-backed) air contents and
 * apply the diff to vis_contents. Called directly by ~56 DM atmos callers
 * (pumps, scrubbers, canisters, vents) after they mutate a turf's air. The Rust
 * turf-processing path does NOT call this — it calls set_visuals() with a
 * precomputed overlay list (see below).
 */
/turf/open/proc/update_visuals() as null
	set_visuals()

/**
 * Recompute this turf's gas overlays from its (arena-backed) air and diff the
 * result into vis_contents. This is the single source of truth for gas visuals.
 *
 * It's called two ways: (a) directly by ~56 DM atmos callers (pumps, canisters,
 * vents) via update_visuals() after they mutate air; (b) by the auxmos turf-
 * processing loop (verdigris turfs.rs::update_visuals -> turf.set_visuals(list))
 * for every turf whose gas changed during the FDM share — this is how a turf that
 * RECEIVED gas from a neighbour (not the injector) gets its overlay updated.
 *
 * Rust publication passes a precomputed overlay list so the main thread does not
 * re-enumerate every changed mixture. Direct DM callers omit the argument and
 * recompute from the authoritative arena mixture. Empty air clears.
 */
/turf/open/proc/set_visuals(list/rust_overlay_types) as null
	// (Formerly refreshed a DM temperature mirror here. Under the /tg/ opaque-handle
	// model there is no mirror — the arena is authoritative and read via
	// return_temperature() — so this per-turf sync is gone. Do NOT re-add a
	// set_temperature() here: writing the arena its own value re-marks the turf active
	// and causes endless re-processing/re-visualising.)
	var/cloud_light = 0
	var/list/new_overlay_types = rust_overlay_types
	var/datum/gas_mixture/air = isnull(rust_overlay_types) ? turf_air() : null
	if(air)
		// get_gases() returns an assoc id -> moles (id = gas-type path). Per-gas meta
		// lives in the global meta table keyed by the same path.
		var/list/gases = air.get_gases()
		var/offset = GET_TURF_PLANE_OFFSET(src) + 1
		for(var/id in gases)
			if(GLOB.nonoverlaying_gases[id])
				continue
			var/list/gas_meta = GLOB.meta_gas_info[id]
			if(!gas_meta?[META_GAS_OVERLAY])
				continue
			var/moles = gases[id]
			if(moles <= gas_meta[META_GAS_MOLES_VISIBLE])
				continue
			cloud_light = max(cloud_light, LAZYACCESS(GLOB.gas_data.custom_luminosity, id) || 0)
			var/list/gas_overlay = gas_meta[META_GAS_OVERLAY][offset]
			LAZYADD(new_overlay_types, gas_overlay[min(TOTAL_VISIBLE_STATES, CEILING(moles / MOLES_GAS_VISIBLE_STEP, 1))])

	if(cloud_light > 0)
		if(!gas_light)
			rel_set(src, nameof(gas_light), new /obj/effect/abstract/gas_light(src))
		set_glow(gas_light, GLOW(cloud_light, 0.5, "#90FFE9"))
	else if(gas_light)
		rel_clear(src, nameof(gas_light))

	var/list/atmos_overlay_types /*: list(/obj/effect/overlay/gas) */ = src.atmos_overlay_types // Cache for free performance

	if (atmos_overlay_types)
		for(var/overlay in atmos_overlay_types-new_overlay_types) //doesn't remove overlays that would only be added
			vis_remove(src, overlay)

	if (length(new_overlay_types))
		if (atmos_overlay_types)
			vis_add(src, new_overlay_types - atmos_overlay_types) //don't add overlays that already exist
		else
			vis_add(src, new_overlay_types)

	UNSETEMPTY(new_overlay_types)
	src.atmos_overlay_types = new_overlay_types
	// The mobs standing here are not told: each breather's air watch (air_watch.dm) hears the crossings of the levels it
	// acts on, visible gas or not.

/proc/typecache_of_gases_with_no_overlays() as /list /*returns: list(path = num)*/
	. = list()
	for (var/gastype /*: path /datum/gas */ in subtypesof(/datum/gas))
		var/datum/gas/gasvar /*: path /datum/gas */ = gastype
		if (!initial(gasvar.gas_overlay))
			.[gastype] = TRUE

/////////////////////////////SIMULATION///////////////////////////////////
// The DM turf-sharing engine (process_cell, LAST_SHARE_CHECK/PLANET_SHARE_CHECK
// macros, archive-based compare/share, the planetary-mix share pass) is DELETED.
// Turf FDM gas sharing and pressure equalization run in the Rust arena now,
// driven by SSair.fire() via the detached process_turfs_auxtools transaction.
// The Rust side dispatches back into DM through
// three callbacks that live in this file: consider_pressure_difference (below),
// air.react(turf) (gas_mixture.dm react bind -> the DM /transformation/gas rules), and
// turf.set_visuals(overlay_list) (above).

//////////////////////////SPACEWIND/////////////////////////////
// consider_pressure_difference is a Rust->DM callback: the arena's FDM/katmos loop
// calls it (turf.consider_pressure_difference(enemy, diff)) for turfs with a
// pressure delta big enough to blow things around. It appends src to
// SSair.high_pressure_delta, which the SSAIR_HIGHPRESSURE fire() step drains into
// high_pressure_movements().

/turf/open/proc/consider_pressure_difference(turf/target_turf, difference as num) as null
	SSair.high_pressure_delta |= src
	if(difference > pressure_difference)
		pressure_direction = get_dir(src, target_turf)
		pressure_difference = difference

// consider_firelocks / handle_decompression_floor_rip are Rust->DM callbacks the baked
// auxmos katmos (equalize/decompression) loop invokes by name via call_id. They exist in
// /tg/ and the auxmos katmos.rs still calls them:
//   turf.consider_firelocks(other)              (katmos equalize + explosively_depressurize)
//   turf.handle_decompression_floor_rip(sum)    (explosively_depressurize)
// Neither had a DM definition here, so the very first equalize/decompression event would
// hit a NonExistentString / missing-proc and panic the FFI call. These are defined on the
// base /turf (not just /turf/open) so the string resolves for any turf the arena hands us.
//
// Pressure boundaries close adjacent firelocks. Floor ripping remains disabled because
// this fork does not model decompression damage to floor tiles.

/// Rust katmos hook: called on a turf when an adjacent turf has a large enough pressure
/// delta that should close firelocks between them.
/turf/proc/consider_firelocks(turf/other) as null
	if(!other)
		return
	// Across a page seam of the continuous exterior a neighbour is one cell away by its canonical cell (exterior_dist()); with no live
	// route (one check per call, as the singularity's eat()) it is get_dist() itself.
	if((length(GLOB.exterior_route_levels) ? exterior_dist(src, other) : get_dist(src, other)) != 1)
		return
	for(var/turf/boundary in list(src, other))
		for(var/obj/machinery/door/firedoor/firelock in boundary)
			if(!firelock.density && !firelock.blocked)
				firelock.close()

/// Rust katmos hook: called during explosive depressurization; /tg rips up floor tiles
/// under strong decompression. No-op stub (see note above). `sum` is the summed transfer.
/turf/proc/handle_decompression_floor_rip(sum) as null
	return

/turf/open/proc/high_pressure_movements() as null
	var/atom/movable/moving_atom
	// ALLOW(spatial): per-active-turf atmos tick, raw loop avoids a list copy
	for(var/thing in src)
		moving_atom = thing
		if (STATE_PEEK(moving_atom, movement_log, last_high_pressure_movement_air_cycle) < SSair.times_fired)
			if (!moving_atom.anchored && !moving_atom?.pulled_by_mob())
				moving_atom.experience_pressure_difference(pressure_difference, pressure_direction)
			else

/atom/movable
	///How much delta pressure is needed for us to move
	var/pressure_resistance = 10 as num

/atom/movable/proc/experience_pressure_difference(pressure_difference as num, direction as num, pressure_resistance_prob_delta = 0 as num) as null
	var/const/PROBABILITY_OFFSET = 25
	var/const/PROBABILITY_BASE_PRECENT = 75
	var/max_force = sqrt(pressure_difference) * (MOVE_FORCE_DEFAULT / 5)
	var/move_prob = 100
	var/resistance = STATE_PEEK(src, movable_misc, move_resist)
	if (pressure_resistance > 0)
		move_prob = (pressure_difference / pressure_resistance * PROBABILITY_BASE_PRECENT) - PROBABILITY_OFFSET
	move_prob += pressure_resistance_prob_delta
	if (move_prob > PROBABILITY_OFFSET && prob(move_prob) && (resistance != INFINITY) && (!anchored && (max_force >= (resistance * MOVE_FORCE_PUSH_RATIO))) || (anchored && (max_force >= (resistance * MOVE_FORCE_FORCEPUSH_RATIO))))
		step(src, direction)
		STATE_SET(src, movement_log, last_high_pressure_movement_air_cycle, SSair.times_fired)

///////////////////////////EXCITED GROUPS/////////////////////////////
// The /datum/excited_group type and its self_breakdown/dismantle/merge_groups/
// garbage_collect/display machinery are DELETED. The transactional Rust turf
// solver owns convergence; nothing references a /datum/excited_group anymore.

////////////////////////SUPERCONDUCTIVITY/////////////////////////////
// Turf heat is the heat domain (verdigris/domains/heat, code/modules/heat/heat.dm):
// each turf pushes its thermal values with update_heat_cell(); read and write the
// solid with get_temperature() / add_heat() / set_temperature(), never a raw var.
// Space turfs are radiative reservoirs, so no turf asks whether it faces space.


/// A light source at the cloud, separate from the reusable overlay in nullspace.
/obj/effect/abstract/gas_light
	name = "luminous vapour"
	anchored = TRUE
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
