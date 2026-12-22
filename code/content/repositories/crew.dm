GLOBAL_DATUM_INIT(crew_repository, /datum/repository/crew, new)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/repository/crew)
/datum/repository/crew
	var/list/cache_data //: list(/datum/cache_entry)

CAPABILITIES(/datum/repository/crew)
	owns_many(nameof(cache_data))

/datum/repository/crew/New()
	..()

/// Each level already stores name-sorted rows for five seconds. Merge
/// nonempty snapshots without mutating them or leaking level order. Share
/// the uniform census when several levels expire on the same read.
/datum/repository/crew/proc/health_data_for_levels(list/levels /*: list(num) */) as /list /*returns: list(list(text = json))*/
	var/list/rows
	var/list/census = list()
	for(var/z in levels)
		var/list/part = health_data(z, census)
		if(length(part))
			rows = rows ? mergeKeyedLists(rows, part, "name") : part.Copy()
	return rows || list()

/datum/repository/crew/proc/health_data(zLevel /*: num */, list/census = null) as /list /*returns: list(list(text = json))*/
	if(!zLevel)
		return list()

	var/z_level = "[zLevel]"
	var/datum/cache_entry/cache_entry = cache_data?[z_level]
	if(!cache_entry)
		cache_entry = new/datum/cache_entry
		rel_add(src, nameof(cache_data), cache_entry, z_level)

	if(COOLDOWN_RUNNING(cache_entry, timestamp))
		return cache_entry.data

	var/list/crewmembers = list()
	var/list/tracked = census?["uniforms"]
	if(isnull(tracked))
		tracked = scan()
		if(census)
			census["uniforms"] = tracked
	for(var/obj/item/clothing/under/C in tracked)
		var/turf/pos = get_turf(C)
		var/area/B = pos?.loc //No sensor in Dorm
		if((C.has_sensor) && (pos?.z == zLevel) && (C.sensor_mode != SUIT_SENSOR_OFF) && !(B.flag_check(AREA_BLOCK_SUIT_SENSORS)) && !(is_jammed(C)) && !(is_vore_jammed(C)))
			if(ishuman(C.loc))
				var/mob/living/carbon/human/H = C.loc
				if(H.get_equipped_item(SLOT_ID_UNIFORM) != C)
					continue

				var/list/crewmemberData /*: list(text = null|num|text) */ = list("dead"=0, "area"="", "x"=-1, "y"=-1, "realZ"=-1, "z"="", "ref" = handle_of(H))

				crewmemberData["sensor_type"] = C.sensor_mode
				crewmemberData["name"] = H.get_authentification_name(if_no_id="Unknown")
				crewmemberData["rank"] = H.get_authentification_rank(if_no_id="Unknown", if_no_job="No Job")
				crewmemberData["assignment"] = H.get_assignment(if_no_id="Unknown", if_no_job="No Job")

				if(C.sensor_mode >= SUIT_SENSOR_BINARY)
					crewmemberData["dead"] = H.stat == DEAD

				if(C.sensor_mode >= SUIT_SENSOR_VITAL)
					crewmemberData["stat"] = H.stat
					// Coarse status from vitality / criticality, plus the vitals
					// the sensors measure.
					crewmemberData["condition"] = sensor_status(H)
					crewmemberData["vitality"] = round(H.vitality() * 100, 1)
					var/datum/diagnosis/D = H.diagnose(/datum/diagnostic_profile/suit_sensors)
					if(D)
						crewmemberData["heartRate"] = D.heart_rate
						crewmemberData["oxygenation"] = D.oxygenation
						crewmemberData["temperature"] = D.temperature
						spent(D)

				if(C.sensor_mode >= SUIT_SENSOR_TRACKING)
					var/area/A = get_area(H)
					crewmemberData["area"] = sanitize(A.get_name())
					crewmemberData["x"] = pos.x
					crewmemberData["y"] = pos.y
					crewmemberData["realZ"] = pos.z
					crewmemberData["z"] = using_map.get_zlevel_name(pos.z)

				crewmembers[++crewmembers.len] = crewmemberData

	crewmembers = sortByKey(crewmembers, "name")
	var/lifetime = 5 SECONDS
	COOLDOWN_START(cache_entry, timestamp, lifetime)
	// Only a reader renews this snapshot. Simultaneous deck expiries coalesce per window.
	after(src, lifetime, PROC_REF(snapshot_expired))
	cache_entry.data = crewmembers

	return crewmembers

/datum/repository/crew/proc/snapshot_expired() as null
	SStgui?.refresh_interface("CrewMonitor")

/datum/repository/crew/proc/scan() as /list /*returns: list(/obj/item/clothing/under)*/
	var/list/tracked /*: list(/obj/item/clothing/under) */ = list()
	for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(isanimal(H.loc))
			var/mob/living/simple_mob/tf_holder = H.loc
			if(tf_holder.tf_mob_holder == H) //Exclude characters that are TFd into other mobs.
				continue
		var/obj/item/equipped_item = H.get_equipped_item(SLOT_ID_UNIFORM)
		if(istype(equipped_item, /obj/item/clothing/under))
			var/obj/item/clothing/under/C = equipped_item
			if(C.has_sensor)
				tracked |= C
	return tracked

