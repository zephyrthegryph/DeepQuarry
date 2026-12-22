// Material behaviours — the working implementation.
//
// A material's three active behaviours (luminescence, radioactivity, toxicity)
// are traits of /datum/material (see material.dm). This file
// owns: the read API, the item-side application, and the component that actually
// makes the behaviour happen. It replaces the earlier half-wired component layer
// (which only carried magnitudes and never irradiated/poisoned anything). The old
// material-synergy system was removed outright — no shims remain.

// ---- Read API --------------------------------------------------------------
// Canonical accessors; structural readers (walls, girders, doors, fuel) go
// through these so the storage can change without touching every site.

/proc/material_luminescence(datum/material/M) as num
	return M ? M.trait(MT_LUMINESCENT) : 0

/proc/material_radioactivity(datum/material/M) as num
	return M ? M.trait(MT_RADIOACTIVE) : 0

/proc/material_toxicity(datum/material/M) as num
	return M ? M.trait(MT_TOXIC) : 0

// ---- Item application ------------------------------------------------------
// Called from each material item's set_material once the material is assigned.
// Configures the item's emissions (light now; rad/tox while carried).

/datum/material/proc/apply_material_behaviors(obj/item/I) as null
	if(!I)
		return
	// Geometry-specific consumers can override thickness; ordinary fabricated
	// items use a five-millimeter representative path through their material.
	I.set_rad_insulation(radiation_transmission(5))
	I.configure_material_behaviors(trait(MT_LUMINESCENT), trait(MT_RADIOACTIVE), trait(MT_TOXIC), icon_colour)
	apply_material_responses(I)

// ---- The emission behaviour ------------------------------------------------
//. The magnitudes live on the item;
// the light is set once, and an item that irradiates or poisons carries the
// material_emission capability, which ticks every 2 s while granted.

CAPABILITY_TYPE(material_emission, CAP_MATERIAL_EMISSION, /datum/capability/material_emission, key = NONE)
/datum/capability/material_emission

/datum/capability/material_emission/entries()
	return list(every(2 SECONDS, then(CAP_PROC(emission_tick))))

/datum/capability/material_emission/proc/emission_tick(datum/act/timer/A) as null
	var/obj/item/I = A.holder
	I.material_emission_step()

/obj/item/proc/configure_material_behaviors(_lum = 0 as num, _rad = 0 as num, _tox = 0 as num, colour = null as text) as null
	var/old_luminescence = STATE_PEEK(src, item_material, mat_luminescence)
	// A material that glows, irradiates and poisons nothing, on an item that never did: nothing to write, light or grant or revoke.
	if(!_lum && !_rad && !_tox && !old_luminescence && !STATE_PEEK(src, item_material, mat_radioactivity) && !STATE_PEEK(src, item_material, mat_toxicity))
		return
	STATE_SET(src, item_material, mat_luminescence, _lum)
	STATE_SET(src, item_material, mat_radioactivity, _rad)
	STATE_SET(src, item_material, mat_toxicity, _tox)
	if(STATE_PEEK(src, item_material, mat_luminescence) > 0)
		var/range = clamp(STATE_PEEK(src, item_material, mat_luminescence) / 20, 0.5, 4)
		var/power = clamp(STATE_PEEK(src, item_material, mat_luminescence) / 30, 0.3, 2)
		set_glow(src, GLOW(range, power, colour))
	else if(old_luminescence > 0)
		set_glow(src, GLOW(0, null, null))
	if(STATE_PEEK(src, item_material, mat_radioactivity) > 0 || STATE_PEEK(src, item_material, mat_toxicity) > 0)
		grant(src, /datum/capability/material_emission, src)
	else
		revoke(src, /datum/capability/material_emission, src)

/// TRUE while the item's material irradiates or poisons.
/obj/item/proc/material_emitting() as num
	return granted(src, /datum/capability/material_emission)

/obj/item/proc/material_emission_step() as null
	var/obj/item/I = src
	if(QDELETED(I))
		return
	if(STATE_PEEK(src, item_material, mat_radioactivity) > 0)
		radiation_pulse(
			I,
			max_range = 3,
			threshold = RAD_LIGHT_INSULATION,
			chance = round(STATE_PEEK(src, item_material, mat_radioactivity) * 0.5, 1),
			minimum_exposure_time = URANIUM_RADIATION_MINIMUM_EXPOSURE_TIME,
			strength = STATE_PEEK(src, item_material, mat_radioactivity),
		)
	if(STATE_PEEK(src, item_material, mat_toxicity) > 0)
		// Sub-lethal but real, only while held bare in hand (loc is the mob). Dose is
		// per fixed 2 s tick; deliberately not scaled by dt.
		var/mob/living/carbon/human/H = I.loc
		if(istype(H))
			H.injure(INJURY_TOXIN, STATE_PEEK(src, item_material, mat_toxicity) * 0.01, null, I, 0, null, INJURE_SILENT)
