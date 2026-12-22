/obj/effect/anomaly/bluespace
	name = "bluespace anomaly"
	icon_state = "bluespace"
	density = TRUE
	anomaly_core_type = /obj/item/assembly/signaler/anomaly/bluespace
	///range from which we can teleport someone
	var/teleport_range = 1 as num
	///Distance we can teleport someone passively
	var/teleport_distance = 4 as num
	danger_mult = 1.1

/obj/effect/anomaly/bluespace/proc/init_wibbly_filters(datum/act/timer/A) as null
	apply_wibbly_filters(src)


/obj/effect/anomaly/bluespace/anomalyEffect()
	..()
	for(var/mob/living/M in exterior_range(teleport_range, src))
		var/susceptibility = GetAnomalySusceptibility(M)
		if(prob(100 * susceptibility))
			do_teleport(M, locate(M.x, M.y, M.z), teleport_distance, channel = TELEPORT_CHANNEL_BLUESPACE)

CAPABILITIES(/obj/effect/anomaly/bluespace)
	after_init(0, then(PROC_REF(init_wibbly_filters)))
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_into)))

/// Something walked into it (the bump action's notice).
/obj/effect/anomaly/bluespace/proc/bumped_into(datum/notice/bumped/A) as null
	var/datum/notice/bumped/N = A
	var/atom/movable/AM = N.bumper
	if(isliving(AM) && prob(100 * GetAnomalySusceptibility(AM)))
		do_teleport(AM, locate(AM.x, AM.y, AM.z), 8, channel = TELEPORT_CHANNEL_BLUESPACE)

/obj/effect/anomaly/bluespace/detonate()
	play_sfx(src, SFX_EFFECTS_COSMIC_ENERGY, vary = FALSE)

	if(!impact_area())
		return
	var/turf/impact_turf = pick(get_area_turfs(impact_area()))

	var/obj/item/radio/beacon/chosen
	var/list/possible /*: list(/obj/item/radio) */ = list()
	for(var/obj/item/radio/beacon in REGISTRY_MEMBERS(REGISTRY_BEACONS))
		var/turf/turf = get_turf(beacon)
		if(!turf)
			continue
		if(!check_teleport_valid(src, turf))
			continue
		possible += beacon

	if(possible.len > 0)
		chosen = pick(possible)

	if(!chosen)
		return

	var/turf/beacon_turf = get_turf(chosen)

	play_sfx(beacon_turf, SFX_EFFECTS_PHASEIN)

	var/datum/announcement/priority/announcement = new/datum/announcement/priority()
	announcement.Announce("Massive bluespace translocation detected", "Anomaly Alert", ANNOUNCER_MSG_BLUESPACE_ANOM)

	var/list/flashers /*: list(/mob/living) */ = list()
	for(var/mob/living/living in exterior_viewers(beacon_turf, null))
		if(living.flash_eyes())
			flashers += living

	var/y_distance = beacon_turf.y - impact_turf.y
	var/x_distance = beacon_turf.x - impact_turf.x
	var/list/available_turfs /*: list(/turf) */ = RANGE_TURFS(12, beacon_turf)
	for(var/atom/movable/movable in urange(12, impact_turf))
		if(istype(movable, /obj/item/radio/beacon) || iseffect(movable) || isEye(movable))
			continue
		if(movable.anchored)
			continue

		var/turf/newloc = locate(movable.x + x_distance, movable.y + y_distance, beacon_turf.z) || pick(available_turfs)
		do_teleport(movable, newloc, no_effects = TRUE)

		if(isliving(movable) && !(movable in flashers))
			var/mob/living/give_sparkles = movable
			give_sparkles.flash_eyes()

/obj/effect/anomaly/bluespace/stabilize(anchor as num, has_core as num)
	. = ..()
	teleport_range = 0

/obj/effect/anomaly/bluespace/big
	immortal = TRUE
	teleport_range = 2
	teleport_distance = 12
	anomaly_core_type = null

CAPABILITIES(/obj/effect/anomaly/bluespace/big)
	after_init(0, then(PROC_REF(init_enlarge)))

/obj/effect/anomaly/bluespace/big/proc/init_enlarge(datum/act/timer/A) as null
	transform *= 3


/obj/effect/temp_visual/circle_wave/bluespace
	color = COLOR_BLUE_LIGHT
	duration = 1 SECONDS
	amount_to_scale = 5

/obj/effect/anomaly/bluespace/anomalyPulse()
	if(!..())
		return

	switch(stats.severity)
		if(0 to 15)
			fx_sparks(src, 3)
		if(16 to 33)
			pulse_teleport(4, 1)
		if(34 to 65)
			pulse_teleport(5, 2)
		else
			pulse_teleport(6, 3)

/obj/effect/anomaly/bluespace/proc/pulse_teleport(range as num, count as num) as null
	var/list/possible /*: list(/obj/item/radio) */ = list()

	for(var/obj/item/radio/beacon in REGISTRY_MEMBERS(REGISTRY_BEACONS))
		var/turf/turf = get_turf(beacon)
		if(!turf)
			continue
		if(!check_teleport_valid(src, turf))
			continue
		possible += beacon

	if(!length(possible))
		return
	var/chosen = pick(possible)

	var/list/things /*: list(/atom/movable) */ = list()
	for(var/atom/movable/thing in exterior_orange(range, get_turf(src)))
		if(istype(thing, /obj/item/radio/beacon) || iseffect(thing) || isEye(thing))
			continue
		if(thing.anchored)
			continue
		things += thing

	if(!length(things))
		return
	for(var/i in 1 to count)
		do_teleport(pick(things), get_turf(chosen))
