GLOBAL_LIST_INIT(bluespace_item_types, list( //: list(path)
	/obj/item/storage/backpack/holding,
	/obj/item/storage/bag/trash/holding,
	/obj/item/storage/pouch/holding,
	/obj/item/storage/belt/utility/holding,
	/obj/item/storage/belt/medical/holding
))

/proc/do_teleport(atom/movable/teleatom, atom/destination, precision = null as num, datum/effect/effect/effectin = null, datum/effect/effect/effectout = null, asoundin /*: /file */ = null, asoundout /*: /file */ = null, no_effects=FALSE as num, channel=TELEPORT_CHANNEL_BLUESPACE as text, forced = FALSE as num) as num
	if(istype(teleatom, /obj/effect) && !istype(teleatom, /obj/effect/dummy/chameleon)) // Earliest check because otherwise sparks will fuck you up
		spent(teleatom)
		return FALSE

	if(isnull(precision))
		precision = 0

	var/default_sparks_in = FALSE // default spark effect when no effectin was supplied

	switch(channel)
		if(TELEPORT_CHANNEL_BLUESPACE)
			var/list/bluespace_things = newlist()
			for(var/item in GLOB.bluespace_item_types)
				bluespace_things |= teleatom.search_contents_for(item)
			if(bluespace_things.len)
				precision = max(rand(1, 100)*bluespace_things.len, 100)
				if(isliving(teleatom))
					var/mob/living/mob = teleatom
					to_chat(mob, span_warning("The bluespace interface on your equipment interferes with the teleport!"))
			if(!effectin && !no_effects)
				default_sparks_in = TRUE

		if(TELEPORT_CHANNEL_QUANTUM)
			if(!effectin && !no_effects)
				default_sparks_in = TRUE

	var/turf/curturf = get_turf(teleatom)
	var/atom/destturf

	destturf = get_teleport_turf(get_turf(destination), precision)

	if(istype(destination, /obj/structure/closet)) // First check if it's a closet, for the bluespace locker funsies...
		destturf = destination

	if(isbelly(destination)) // And if it goes STRAIGHT to a belly? Toss them there. (If pref matches, of course)
		var/obj/belly/belly = destination
		if(can_spontaneous_vore(belly.owner, teleatom) && belly.owner != teleatom)
			destturf = destination

	// HOLD IT! destturf? Hell nah, televore finally works again.
	// Now CHECK if someone capable of televoring is in the same turf...

	if(isliving(teleatom))
		var/mob/living/telemob = teleatom
		var/mob/living/mob = locate_within(destturf, /mob/living)
		if(can_spontaneous_vore(mob, telemob))
			destturf = vore_selected_of(mob)
		else if(can_spontaneous_vore(telemob, mob))
			vore_selected_of(telemob).nom_atom(mob)

	if(!destturf || !curturf)
		return FALSE

	if(!forced)
		if(!check_teleport_valid(teleatom, destturf, channel, original_destination = destination))
			if(ismob(teleatom))
				teleatom.balloon_alert(teleatom, "something holds you back!")
			return FALSE


	if(isobserver(teleatom))
		teleatom.forceMove(destturf)
		return TRUE

	tele_play_specials(teleatom, curturf, effectin, asoundin)
	if(default_sparks_in)
		fx_sparks(curturf, 5)

	if(buckle_of(teleatom).movable) // Specifically office chairs. Fuck you.
		teleatom.set_buckle_movable(FALSE)

	var/success = teleatom.forceMove(destturf)

	teleatom.set_buckle_movable(buckle_of_type(teleatom.type).movable)// Double fuck you, office chairs

	if(!success)
		return FALSE

	. = TRUE


	if(teleatom.has_buckled_mobs())
		for(var/mob/living/rider in teleatom?.buckled_mob_list())
			teleatom.unbuckle_mob(rider, TRUE)

			var/rider_success = do_teleport(rider, destination, precision, channel = channel, no_effects = TRUE)
			if(!rider_success)
				continue

			if(get_turf(rider) != destturf)
				to_chat(rider, span_warning("As you come to your senses, you realize you aren't riding [teleatom] anymore!"))
				continue

			teleatom.buckle_mob(rider, GLOB.authority_forced)

/proc/tele_play_specials(atom/movable/teleatom, atom/location, datum/effect/effect/system/effect, sound /*: /file */) as null
	if(!location)
		return

	if(sound)
		playsound(location, sound, 60, TRUE)
	if(effect)
		effect.attach()
		effect.start()

/proc/is_safe_turf(turf/random_location, dense_atoms = FALSE as num, no_teleport = FALSE as num) as num
	. = FALSE
	if(!isfloorturf(random_location))
		return
	var/turf/floor_turf = random_location
	var/area/destination_area = floor_turf.loc

	if(no_teleport && destination_area.flag_check(AREA_BLOCK_PHASE_SHIFT))
		return

	if(!dense_atoms)
		var/density_found = FALSE
		for(var/atom/movable/found_movable in turf_contents_of_type(floor_turf, /atom/movable))
			if(found_movable.density)
				density_found = TRUE
				break
		if(density_found)
			return

/// The turfs a teleport aimed at `center` may land on: the square of radius `precision` about it, through a route's seams on its canonical cells
/// (exterior_turfs_around(): exactly RANGE_TURFS() off a route), less the areas that block phasing.
/proc/get_teleport_turfs(turf/center, precision = 0 as num) as /list /*returns: list(/turf)*/
	if(!precision)
		return list(center)
	var/list/posturfs /*: list(/turf) */ = list()
	for(var/turf/T in exterior_turfs_around(center, precision))
		var/area/A = T.loc
		if(!A.flag_check(AREA_BLOCK_PHASE_SHIFT))
			posturfs.Add(T)
	return posturfs

/proc/get_teleport_turf(turf/center, precision = 0 as num) as /turf
	var/list/turfs /*: list(/turf) */ = get_teleport_turfs(center, precision)
	if(length(turfs))
		return pick(turfs)

/proc/check_teleport_valid(atom/teleported_atom, atom/destination, channel, atom/original_destination = null) as num
	if(isnull(destination))
		return FALSE

	var/area/origin_area = get_area(teleported_atom)

	var/area/destination_area = get_area(destination)

	if(has_trait(teleported_atom, TRAIT_NO_TELEPORT))
		return FALSE

	if(origin_area.flag_check(AREA_BLOCK_PHASE_SHIFT) || destination_area.flag_check(AREA_BLOCK_PHASE_SHIFT))
		return FALSE

	return TRUE

// Gets the topmost teleportable container
/proc/get_teleportable_container(atom/movable/teleportable, container_flags = ALL as num) as /atom/movable
	while(ismovable(teleportable.loc))
		if(!(container_flags & TELEPORT_CONTAINER_INCLUDE_STORAGE) && isitem(teleportable))
			var/obj/item/item = teleportable
			if(item.storage_depth(item.loc))
				break
		var/atom/movable/movable = teleportable.loc
		if(movable.anchored)
			break
		if(isliving(movable))
			var/mob/living/living = movable
			if(!(container_flags & TELEPORT_CONTAINER_INCLUDE_INVENTORY))
				var/list/equipped = living.get_equipped_items(INCLUDE_HELD|INCLUDE_POCKETS)
				if((teleportable in equipped) && !has_trait(teleportable, TRAIT_NODROP))
					if(istype(teleportable, /obj/item/rig) && (container_flags & TELEPORT_CONTAINER_INCLUDE_SEALED_RIGSUIT))
						var/obj/item/rig/rigsuit = teleportable
						var/sealed = TRUE
						for(var/obj/item/clothing/part as anything in rigsuit)
							if((part == rigsuit || part.loc != rigsuit) && rigsuit.offline)
								sealed = FALSE
								break
						if(!sealed)
							break
					else
						break
			if(living?.buckled_to())
				var/atom/movable/_tmp_buck_2 = living?.buckled_to()
				if(_tmp_buck_2.anchored)
					break
				else
					var/obj/buckle_obj = living?.buckled_to()
					buckle_obj.unbuckle_mob(living)
		if(!(container_flags & TELEPORT_CONTAINER_INCLUDE_CLOSET) && istype(movable, /obj/structure/closet))
			break
		if(!(container_flags & TELEPORT_CONTAINER_INCLUDE_MECH_EQUIPMENT) && istype(movable, /obj/item/mecha_parts/mecha_equipment))
			break
		if(!(container_flags & TELEPORT_CONTAINER_INCLUDE_VEHICLE) && istype(movable, /obj/vehicle))
			var/obj/vehicle/vehicle = movable
			if(vehicle.load)
				break
		teleportable = movable
	return teleportable
