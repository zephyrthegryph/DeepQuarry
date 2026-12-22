// LINDA atmospherics rewrite (commit 6fdac16ef1). gas_mixture var accesses (e.g. mix.total_moles) converted to proc calls (mix.total_moles()) for the LINDA engine API. Bulk rewrite by tools/verdigris/linda_rewrite_fluff_atmos.py.
// Bracketed at file-header rather than per-hunk because the
// edits are mechanical and span the whole file; the commit SHA
// is the source of truth for per-line diff context.

/datum/technomancer/spell/radiance
	name = "Radiance"
	desc = "Causes you to be very radiant, glowing brightly in visible light, thermal energy, and deadly ionizing radiation.  Note \
	that this WILL affect you."
	enhancement_desc = "Radiation will not affect the caster or their allies."
	spell_power_desc = "Spell power increases the amount of radiation and heat radiated, as well as the radius."
	cost = 100
	obj_path = /obj/item/spell/radiance
	category = OFFENSIVE_SPELLS

/obj/item/spell/radiance
	name = "radiance"
	desc = "You will glow with a radiance similar to that of Supermatter."
	icon_state = "radiance"
	aspect = ASPECT_LIGHT
	var/power = 250 as num
	toggled = 1

CAPABILITIES(/obj/item/spell/radiance)
	setup(PROC_REF(announce_cast))
	every(2 SECONDS, then(PROC_REF(radiance_step)))
	look_glow(GLOW(7, 4, "#D9D900"))

/// Admins are told the radiance is cast.
/obj/item/spell/radiance/proc/announce_cast() as null
	log_and_message_admins("has casted [src].", owner_ref())

// admins are told the maintained spell stopped.
/obj/item/spell/radiance/on_destroy(force as num)
	log_and_message_admins("has stopped maintaining [src].", owner_ref())
	..()

/obj/item/spell/radiance/proc/radiance_step(datum/act/timer/A) as null
	var/turf/T = get_turf(src)
	var/datum/gas_mixture/removed = null
	var/datum/gas_mixture/env = null
	var/adjusted_power = calculate_spell_power(power)

	if(!istype(T, /turf/space))
		env = T.return_air()
		removed = env.remove(0.25 * env.total_moles())	//Remove gas from surrounding area

		var/thermal_power = 300 * adjusted_power

		heat_add(removed, thermal_power, HEAT_SOURCE_SPELL)
		heat_set(removed, between(0, removed.return_temperature(), 10000), HEAT_SOURCE_SPELL)

		env.merge(removed)

	for(var/mob/living/L in exterior_range(T, round(sqrt(adjusted_power / 2))))
		if(check_for_scepter() && is_ally(L))
			continue
		var/radius = max(exterior_dist(L, src), 1)
		var/rads = (adjusted_power / 10) * ( 1 / (radius**2) )
		L.apply_effect(rads, IRRADIATE)
	adjust_instability(2)
