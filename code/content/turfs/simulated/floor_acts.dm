// Floors use integrity (damage.md §5, D-turf): the tile's condition is its
// integrity. Below `integrity_failure` the tile breaks (break_tile()); at zero
// the tile is torn up to plating, and plating torn up again opens to the base
// turf. `broken`/`burnt` stay as the icon state of that condition only.
/turf/simulated/floor
	max_integrity = FLOOR_INTEGRITY

/// Floors take blast on their own ladder so a heavy blast still breaches the
/// deck: the epicentre opens it to the base turf outright, the rest is a
/// blast packet on the tile's integrity.
/turf/simulated/floor/receive_explosion(severity as num)
	if(resistance_flags & BOMB_PROOF)
		return 0
	if(react_to_entry(DAMAGE_ENTRY_EXPLOSION, severity)) // the ladder below is not a DAMAGE_ENTRY_EXPLOSION packet
		return 0
	switch(round(severity))
		if(1)
			ChangeTurf(get_base_turf_by_area(src))
			return max_integrity
		if(2)
			// A breach keeps the old odds (40% lattice, 40% open deck); the
			// rest of the ring is a blast packet on the tile.
			if(prob(40))
				if(prob(33))
					new /obj/item/stack/material/steel(src)
				ReplaceWithLattice()
				return max_integrity
			if(prob(66))
				ChangeTurf(get_base_turf_by_area(src))
				return max_integrity
			hotspot_expose(1000, CELL_VOLUME)
			return deal_damage(DAMAGE_BLAST, rand(FLOOR_INTEGRITY * 0.5, FLOOR_INTEGRITY * 1.5), flags = DAMAGE_PACKET_SILENT)
		if(3)
			if(prob(50))
				hotspot_expose(1000, CELL_VOLUME)
			return deal_damage(DAMAGE_BLAST, rand(0, FLOOR_INTEGRITY * 0.75), flags = DAMAGE_PACKET_SILENT)
	return 0

/// Rounds that stop on a floor and blobs spreading over it leave the deck
/// alone, as before integrity: only blasts and flame wear a floor down.
/turf/simulated/floor/projectile_damage(obj/item/projectile/P, def_zone as text)
	return 0

CAPABILITIES(/turf/simulated/floor)
	configure(atom_rules(uses_integrity = TRUE, integrity_failure = FLOOR_INTEGRITY_FAILURE))
	extend(/datum/act/hit/blob, instead(then(GLOBAL_PROC_REF(act_absorbed))))
	ref_one(nameof(flooring), /datum/decl/flooring)
	param(nameof(floortype_at_make), pos = 1)
	setup(PROC_REF(floor_start))
	op("floor_item_help", item(/obj/item), stance(I_HELP), priority(OP_PRIORITY_DEFAULT - 2), then(PROC_REF(floor_item_help)))
	op("floor_item_disarm", item(/obj/item), stance(I_DISARM), priority(OP_PRIORITY_DEFAULT - 2), label("Hit the floor"), then(PROC_REF(floor_item_disarm)))
	op("floor_item_grab", item(/obj/item), stance(I_GRAB), priority(OP_PRIORITY_DEFAULT - 2), then(PROC_REF(floor_item_grab)))
	// The Menu line for engraving: only for something sharp on a surface that takes it (a click in the grab stance still reaches it through floor_item_grab).
	op("floor_engrave_graffiti", item(/obj/item), origin(ORIGIN_MENU), priority(OP_PRIORITY_DEFAULT - 3), label("Engrave graffiti"), when(req(TYPE_PROC_REF(/turf, engraved_by_held))), then(PROC_REF(floor_graffiti_alt)))
	op("floor_item_hurt", item(/obj/item), stance(I_HURT), priority(OP_PRIORITY_DEFAULT - 2), label("Hit the floor"), then(PROC_REF(floor_item_hurt)))
	floor_construction()
	// Laying a flooring from a stack in hand: the build time is the flooring's (floor_item starts it).
	op("lay_flooring", ai(), takes("flooring"), wait(PROC_REF(lay_flooring_time)), then(PROC_REF(lay_flooring)))
	op("floor_graffiti", hand(), ungated(), gesture(GESTURE_ALT), priority(OP_PRIORITY_DEFAULT - 1), label("Graffiti"), when(req(TYPE_PROC_REF(/turf, engraved_by_held))), then(PROC_REF(floor_graffiti_alt)))
	on_change(nameof(flooring), ANY, then(PROC_REF(edge_inputs_changed)))
	on_change(nameof(flooring_override), ANY, then(PROC_REF(edge_inputs_changed)))
	on_change(nameof(plating_exposed), ANY, then(PROC_REF(edge_inputs_changed)))
	on_change(nameof(scorch_state), ANY, then(PROC_REF(edge_inputs_changed)))
	on_change(nameof(plating_damage_state), ANY, then(PROC_REF(edge_inputs_changed)))
	on_change(nameof(broken), ANY, then(PROC_REF(edge_inputs_changed)))
	on_change(nameof(burnt), ANY, then(PROC_REF(edge_inputs_changed)))

/// The tile breaks as its condition crosses the failure fraction.
/turf/simulated/floor/on_update_integrity(old_value as num, new_value as num)
	. = ..()
	var/failure_amount = atom_rules_of(src).integrity_failure * max_integrity
	if(old_value > failure_amount && new_value <= failure_amount && new_value > 0)
		break_tile()

/turf/simulated/floor/atom_destruction(damage_flag as num|text)
	. = ..()
	if(is_plating())
		if(prob(33))
			new /obj/item/stack/material/steel(src)
		if(prob(50))
			ReplaceWithLattice()
		else
			ChangeTurf(get_base_turf_by_area(src))
		return
	if(prob(33))
		new /obj/item/stack/material/steel(src)
	// The torn-up tile leaves damaged plating with a fresh condition.
	break_tile_to_plating()
	update_integrity(max_integrity * atom_rules_of(src).integrity_failure)

/// Restore the tile's condition (new flooring, welded dents).
/turf/simulated/floor/proc/restore_floor_integrity() as null
	if(atom_rules_of(src).uses_integrity)
		repair_damage(max_integrity)

/// Flame contact on a simulated turf (the atom_fire_act notice): its declared heat damage (floor tiles
/// scorch and lift, walls melt).
/turf/simulated/proc/scorch_on_fire(datum/act/A) as null
	var/datum/notice/atom_fire_act/N = A
	burn(N.exposed_temperature)

/// Heat damage from flame contact at `exposed_temperature`; none by default.
/turf/simulated/proc/burn(exposed_temperature as num) as null
	return

/turf/simulated/floor/burn(exposed_temperature as num)

	var/temp_destroy = get_damage_temperature()
	if(!burnt && prob(5))
		burn_tile(exposed_temperature)
	else if(temp_destroy && exposed_temperature >= (temp_destroy + 100) && prob(1) && !is_plating())
		// The flame tears the tile up through its integrity (to plating).
		deal_damage(DAMAGE_THERMAL, get_integrity(), flags = DAMAGE_PACKET_SILENT | DAMAGE_PACKET_UNARMORED)
		burn_tile(exposed_temperature)
		feed_lingering_fire(0.35) // Lingering fire, feeding fires
	return

//should be a little bit lower than the temperature required to destroy the material
/turf/simulated/floor/proc/get_damage_temperature() as num
	return flooring ? flooring.damage_temperature : null
