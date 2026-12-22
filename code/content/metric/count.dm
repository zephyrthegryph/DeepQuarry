/*
 * Procs for counting active players in different situations. Returns the number of active players within the given cutoff.
 */

/datum/metric/proc/count_all_outdoor_mobs(cutoff = 75 as num) as num
	var/num = 0
	for(var/mob/living/L in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		var/turf/T = get_turf(L)
		if(istype(T) && !istype(T, /turf/space) && T.is_outdoors())
			if(assess_player_activity(L) >= cutoff)
				num++
	return num

/datum/metric/proc/count_all_space_mobs(cutoff = 75 as num, respect_z = TRUE as num) as num
	var/num = 0
	for(var/mob/living/L in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		var/turf/T = get_turf(L)
		if(istype(T, /turf/space) && istype(T.loc, /area/space))
			if(respect_z && !(L.z in using_map.station_levels))
				continue
			if(assess_player_activity(L) >= cutoff)
				num++
	return num

// Gives a count of how many human mobs of a specific species are on the station.
// Note that `ignore_synths` makes this proc ignore posibrains and drones, but NOT cyborgs, as they are still the same species in-universe.
/datum/metric/proc/count_all_of_specific_species(species_name as text, ignore_synths = TRUE as num, cutoff = 75 as num, respect_z = TRUE as num) as num
	var/num = 0
	for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(respect_z && !(H.z in using_map.station_levels))
			continue
		if(ignore_synths && HAS_SYNTHETIC_BIOLOGY(H) && H.get_FBP_type() != FBP_CYBORG)
			continue
		if(H.species.name == species_name)
			if(assess_player_activity(H) >= cutoff)
				num++
	return num

// Gives a count of how many FBPs of a specific type there are on the station.
/datum/metric/proc/count_all_FBPs_of_kind(desired_FBP_class as text, cutoff = 75 as num, respect_z = TRUE as num) as num
	var/num = 0
	for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(respect_z && !(H.z in using_map.station_levels))
			continue
		if(H.get_FBP_type() != desired_FBP_class)
			continue
		if(assess_player_activity(H) >= cutoff)
			num++
	return num

// Like above, but for all FBPs.
/datum/metric/proc/get_all_antags(cutoff = 75 as num) as /list /*returns: list(/mob/living)*/
	. = list()
	for(var/mob/living/L in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(L.mind && SSantag.player_is_antag(L.mind) && assess_player_activity(L) >= cutoff)
			. += L

/datum/metric/proc/count_all_antags(cutoff = 75 as num) as num
	var/list/L /*: list(/mob/living) */ = get_all_antags(cutoff)
	return L.len
