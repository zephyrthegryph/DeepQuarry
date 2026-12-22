// The light an atom casts (doc/rewrite/proposals/base_vars.md, "Light"). There are no light_range / light_power / light_color vars on /atom.
//
//	CAPABILITIES(/obj/machinery/floor_light)
//		configure(light_glow(range = 3, color = "#ffffff"))   // the type's light: per-type data, no instance cost
//	set_glow(src, GLOW(5, null, null))                       // a run-time change (what set_glow(src, GLOW(null, null, null)) did): null keeps that part
//	set_glow(src, GLOW_OFF)                                  // dark
//	glow_of(A).range / .power / .color                       // what the light system casts; glow_of_type(path) for a type's declaration
//
// A type's light is a type trait (code/engine/declare/type_traits.dm). It is cast as declared: /atom/var/light_on (the switch) is TRUE by default,
// so a declared glow lights with no write at init, and a lamp that starts off declares `light_on = FALSE` (light_declared_glow_casts holds
// every declared light to that). set_glow() gives the atom its own copy (set_trait()) and, as set_glow(src, GLOW(null, null, null)) did, turns the
// light on for a range above 0 and off for 0. A look's light (look.glow(), look_glow()) goes through set_glow() too. The light system
// (update_light(), /datum/light_source, overlay lighting) reads only glow_of() and atom_casts_light(); the setters (set_light_range() and the rest)
// each reconcile the source, so a caller that skips set_glow() because nothing changed cannot leave the source out of step.

STATIC_ENTRY(light_glow)

/proc/light_glow(range = null as num, power = null as num, color = null as text) as /datum/entry
	return entry_make(ENTRY_LIGHT_GLOW, null, list("range" = range, "power" = power, "color" = color))

/datum/type_trait/light_glow
	/// Range in tiles; 0 is no light.
	var/range = 0 as num
	/// Intensity: the stronger, the fewer shadows on the lit area.
	var/power = 1 as num
	/// The colour, an RGB string.
	var/color = COLOR_WHITE as text

/datum/type_trait/light_glow/copy_values(datum/type_trait/light_glow/into)
	into.range = range
	into.power = power
	into.color = color

/datum/entry_engine/type_trait/light_glow
	kind = ENTRY_LIGHT_GLOW
	trait_type = /datum/type_trait/light_glow
	publish_key = LIGHT_GLOW_KEY
	base_type = /atom
	var_names = list("light_range" = "range", "light_power" = "power", "light_color" = "color")

/// The light `A` casts while its light is on (its own values once set_glow() wrote one). Read only.
READS_AS(/proc/glow_of, LIGHT_GLOW_KEY)
/proc/glow_of(atom/A) as /datum/type_trait/light_glow
	READS_FROM(A)
	return type_trait_of(A, ENTRY_LIGHT_GLOW)

/// The light a type declares (no instance): the old initial(light_range).
/proc/glow_of_type(type /*: path */) as /datum/type_trait/light_glow
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_LIGHT_GLOW)

/**
 * Sets the light `A` casts: `glow` is GLOW(range, power, color), a null part keeping the current one. As set_glow(src, GLOW(null, null, null)) did, a range above 0
 * turns the light on and 0 turns it off; a range below MINIMUM_USEFUL_LIGHT_RANGE is raised to it. Returns TRUE when anything changed.
 */
/// FALSE for an atom that never casts a light, whatever sets one (a fancy shuttle wall).
/atom/proc/accepts_glow() as num
	return TRUE

/proc/set_glow(atom/A, list/glow /*: list(num|text|null) */, on = null as num) as num
	if(isnull(A) || QDELETED(A) || !islist(glow) || !A.accepts_glow())
		return FALSE
	var/range = length(glow) >= 1 ? num_or_null(glow[1]) : null
	var/power = length(glow) >= 2 ? num_or_null(glow[2]) : null
	var/color = length(glow) >= 3 ? text_or_null(glow[3]) : null
	if(range > 0 && range < MINIMUM_USEFUL_LIGHT_RANGE)
		range = MINIMUM_USEFUL_LIGHT_RANGE // just brighter than the soft light around players
	if(isnull(on) && !isnull(range))
		on = range > 0
	// One trait write for the three parts: the setters (set_light_power() and the rest) each took the trait, copied it, wrote a field and published the
	// key, so a glow of three parts did that three times. The notices keep their order and their old values; the source is reconciled once at the end.
	var/datum/type_trait/light_glow/now = glow_of(A)
	var/old_power = now.power
	var/old_range = now.range
	var/old_color = now.color
	var/power_moves = !isnull(power) && power != old_power
	var/range_moves = !isnull(range) && range != old_range
	var/color_moves = !isnull(color) && color != old_color
	var/changed = FALSE
	if(power_moves || range_moves || color_moves)
		var/datum/type_trait/light_glow/own = type_trait_own(A, ENTRY_LIGHT_GLOW)
		if(power_moves)
			own.power = power
		if(range_moves)
			own.range = range
		if(color_moves)
			own.color = color
		tracked_changed(A, LIGHT_GLOW_KEY)
		if(power_moves)
			PUBLISH(A, atom_update_light_power, old_power = old_power)
			if(!isnull(old_power))
				changed = TRUE
		if(range_moves)
			PUBLISH(A, atom_update_light_range, old_range = old_range)
			if(!isnull(old_range))
				changed = TRUE
		if(color_moves)
			PUBLISH(A, atom_update_light_color, old_color = old_color)
			if(!isnull(old_color))
				changed = TRUE
	var/switched = !isnull(on) && !isnull(A.set_light_on(on)) // set_light_on() reconciles the source itself
	if(switched)
		changed = TRUE
	else if(power_moves || range_moves || color_moves)
		A.light_changed()
	return changed // the source was reconciled once (light_changed())
