// The datums that emit light. A light source tracks its atom's glow (range, power, colour) and the turf it shines from; the light
// itself is its reach in the corner layer (client_glow.dm, client_shadow.dm, lighting_smoothing.dm).

/datum/light_source
	///The atom we're emitting light from (for example a mob if we're from a flashlight that's being held).
	var/atom/top_atom
	///The atom that we belong to.
	var/atom/source_atom

	///The turf under the source atom.
	var/turf/source_turf
	///Intensity of the emitter light.
	var/light_power as num|null
	/// The range of the emitted light.
	var/light_range as num|null
	/// The colour of the light, string, decomposed by parse_light_color()
	var/light_color as text|null

	// The colour, 0..1 a channel (PARSE_LIGHT_COLOR): the gameplay light level weighs the light by it (client_light_level()).
	var/lum_r as num|null
	var/lum_g as num|null
	var/lum_b as num|null

	/// Whether we have applied our light yet or not.
	var/applied = FALSE as num
	/// whether we are to be added to SSlighting's sources_queue list for an update
	var/needs_update = LIGHTING_NO_UPDATE as num

CAPABILITIES(/datum/light_source)
	ref_one(nameof(top_atom), /atom)
	ref_one(nameof(source_atom), /atom)

/datum/light_source/New(atom/owner, atom/top)
	rel_set(src, nameof(source_atom), owner) // Set our new owner (it owns us in its `light` var).
	rel_add(source_atom, nameof(source_atom.light_sources), src)
	rel_set(src, nameof(top_atom), top)
	if (top_atom != source_atom)
		rel_add(top_atom, nameof(top_atom.light_sources), src)

	// A turf, never the top atom itself: holding a movable here until the first update_corners()
	// kept a top atom deleted in the meantime alive -> hard delete -> GC_FAILURE_HARD_LOOKUP search.
	source_turf = get_turf(top_atom) // ALLOW(ownership): lighting engine turf cache, rewritten on every light move; a turf relation index entry per move would grow without bound

	light_power = glow_of(source_atom).power
	light_range = glow_of(source_atom).range
	light_color = glow_of(source_atom).color

	PARSE_LIGHT_COLOR(src)

	update()

// lighting engine: the source leaves SSlighting's queue (while queued; SSlighting.fire() steps
// back one when update_corners() deletes it) and its reach leaves the corner layer.
/datum/light_source/on_destroy(force as num)
	if(needs_update != LIGHTING_NO_UPDATE)
		SSlighting.unqueue_source(src)
	client_glow_clear()
	..()

// Yes this doesn't align correctly on anything other than 4 width tabs.
// If you want it to go switch everybody to elastic tab stops.
// Actually that'd be great if you could!
#define EFFECT_UPDATE(level)				\
	if (needs_update == LIGHTING_NO_UPDATE) \
		SSlighting.queue_source(src); 	\
	if (needs_update < level)				\
		needs_update = level;				\

// This proc will cause the light source to update the top atom, and add itself to the update queue.
/datum/light_source/proc/update(atom/new_top_atom) as null
	// This top atom is different.
	if (new_top_atom && new_top_atom != top_atom)
		if(top_atom != source_atom && top_atom.light_sources) // Remove ourselves from the light sources of that top atom.
			rel_remove(top_atom, nameof(top_atom.light_sources), src)

		rel_set(src, nameof(top_atom), new_top_atom)

		if (top_atom != source_atom)
			rel_add(top_atom, nameof(top_atom.light_sources), src) // Add ourselves to the light sources of our new top atom.

	EFFECT_UPDATE(LIGHTING_CHECK_UPDATE)

// Will force an update without checking if it's actually needed.
/datum/light_source/proc/force_update() as null
	EFFECT_UPDATE(LIGHTING_FORCE_UPDATE)

/datum/light_source/proc/update_corners() as null
	var/update = FALSE
	var/atom/source_atom = src.source_atom

	if (QDELETED(source_atom))
		spent(src)
		return

	if (glow_of(source_atom).power != light_power)
		light_power = glow_of(source_atom).power
		update = TRUE

	if (glow_of(source_atom).range != light_range)
		light_range = glow_of(source_atom).range
		update = TRUE

	if (!top_atom)
		rel_set(src, nameof(top_atom), source_atom)
		update = TRUE

	if (!light_range || !light_power)
		spent(src)
		return

	if (isturf(top_atom))
		if (source_turf != top_atom)
			source_turf = top_atom // ALLOW(ownership): lighting engine turf cache, rewritten on every light move; a turf relation index entry per move would grow without bound
			update = TRUE
	else if (top_atom.loc != source_turf)
		source_turf = get_turf(top_atom) // ALLOW(ownership): lighting engine turf cache, rewritten on every light move; a turf relation index entry per move would grow without bound
		update = TRUE

	if (!isturf(source_turf))
		applied = FALSE // in nullspace: drawn again in full once it is back on a turf
		return

	if (light_range && light_power && !applied)
		update = TRUE

	if (glow_of(source_atom).color != light_color)
		light_color = glow_of(source_atom).color
		PARSE_LIGHT_COLOR(src)
		update = TRUE

	if (update)
		needs_update = LIGHTING_CHECK_UPDATE
		applied = TRUE
	else if (needs_update == LIGHTING_CHECK_UPDATE)
		return //nothing's changed

	client_glow_apply() // the light is its reach in the corner layer (client_glow.dm)

#undef EFFECT_UPDATE
