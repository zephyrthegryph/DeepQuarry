/obj/effect/landmark
	name = "landmark"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "x2"
	anchored = TRUE
	invisibility = INVISIBILITY_ABSTRACT
	var/delete_me = FALSE as num
	/// The first part of its tag (landmark_tag()).
	var/tag_kind = "landmark" as text

REGISTRY_MEMBERSHIP(/obj/effect/landmark, REGISTRY_LANDMARKS)

REGISTRY_MEMBERSHIP(/obj/effect/landmark, REGISTRY_LATEJOIN)

CAPABILITIES(/obj/effect/landmark)
	configure(movable_motion(unacidable = TRUE))
	configure(atom_rules(simulated = FALSE))
	setup(PROC_REF(simulate_latejoin))
	setup(PROC_REF(record_named_coordinate))
	setup(PROC_REF(record_special_coordinates))
	membership(joins = REGISTRY_LANDMARKS)
	registry(REGISTRY_LATEJOIN, when_proc = PROC_REF(is_latejoin_landmark))
	map_resolver(GLOBAL_PROC_REF(resolve_landmark))
	derives(nameof(tag), PROC_REF(landmark_tag))

/// The map resolver of landmarks: a coordinate-only landmark (spawn points, event starts) becomes a
/// row in its coordinate registry and never an atom; costume landmarks roll their costume. Any
/// other landmark (one that stays, or a subtype with work of its own) is made normally.
/proc/resolve_landmark(atom/loc, path /*: path */, list/varedits /*: record(name = text|null) */) as num
	if(ispath(path, /obj/effect/landmark/costume))
		loot_spawn(path, loc, varedits)
		return TRUE
	if(path != /obj/effect/landmark && !ispath(path, /obj/effect/landmark/start) && !ispath(path, /obj/effect/landmark/virtual_reality))
		return FALSE
	var/obj/effect/landmark/P /*: path /obj/effect/landmark */ = path
	var/list/registry /*: list(/turf) */ = landmark_coordinate_registry(MAP_VAR(P, varedits, name))
	if(!registry)
		return FALSE
	var/turf/T = get_turf(loc)
	if(T)
		registry += T
	return TRUE

/// The coordinate registry a coordinate-only landmark name records into (the landmark itself is
/// never kept), or null for a landmark that stays an atom.
/proc/landmark_coordinate_registry(name as text) as /list /*returns: list(/turf)*/
	switch(name) //some of these are probably obsolete
		if("monkey")
			return GLOB.monkeystart
		if("start")
			return GLOB.newplayer_start
		if("JoinLateGateway")
			return GLOB.latejoin_gateway
		if("JoinLateStationGateway")
			return GLOB.latejoin_gatewaystation
		if("JoinLateSifPlains")
			return GLOB.latejoin_plainspath
		if("JoinLateFuelDepot")
			return GLOB.latejoin_fueldepot
		if("JoinLateTyrVillage")
			return GLOB.latejoin_tyrvillage
		if("JoinLateTheDark")
			return GLOB.latejoin_thedark
		if("JoinLateElevator")
			return GLOB.latejoin_elevator
		if("JoinLateCryo")
			return GLOB.latejoin_cryo
		if("JoinLateCyborg")
			return GLOB.latejoin_cyborg
		if("prisonwarp")
			return GLOB.prisonwarp
		if("prisonsecuritywarp")
			return GLOB.prisonsecuritywarp
		if("blobstart")
			return GLOB.blobstart
		if("xeno_spawn")
			return GLOB.xeno_spawn
		if("endgame_exit")
			return GLOB.endgame_safespawns
		if("bluespacerift")
			return GLOB.endgame_exits
		if("vinestart")
			return GLOB.vinestart
	return null

/// What locate("[kind]*[name]") finds it by (derives(), at init).
/obj/effect/landmark/proc/landmark_tag() as text
	return "[tag_kind]*[name]"

/// Initial membership is decided once; changing a landmark name later does not reclassify it.
/obj/effect/landmark/proc/is_latejoin_landmark(datum/act/A) as num
	return name == "JoinLate"

/// The latejoin landmark is simulated, since its spawn point has to move (setup hook; always use the registry with get_turf).
/obj/effect/landmark/proc/simulate_latejoin() as null
	if(name == "JoinLate")
		set_simulated(TRUE)

// Landmarks survive deletion unless flagged delete_me or forced.
/obj/effect/landmark/lifecycle_keep(force as num)
	return !delete_me && !force

/obj/effect/landmark/start
	name = "start"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "x"
	anchored = TRUE
	tag_kind = "start"


/obj/effect/landmark/virtual_reality
	name = "virtual_reality"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "x"
	anchored = TRUE
	tag_kind = "virtual_reality"


/obj/effect/landmark/costume

// Costume spawners roll their costume at map time (resolve_landmark()); the base picks one.
CAPABILITIES(/obj/effect/landmark/costume)
	loot(table = list(loot_types(1, subtypesof(/obj/effect/landmark/costume))))
CAPABILITIES(/loot/costume/cueball)
	loot(table = list(/obj/item/clothing/head/cueball), chance = 30)
CAPABILITIES(/loot/costume/cyborg_mask)
	loot(table = list(/obj/item/clothing/mask/gas/cyborg), chance = 25)

/obj/effect/landmark/costume/chicken
CAPABILITIES(/obj/effect/landmark/costume/chicken)
	configure(loot(all = list(/obj/item/clothing/suit/chickensuit, /obj/item/clothing/head/chicken, /obj/item/reagent_containers/food/snacks/egg)))
/obj/effect/landmark/costume/gladiator
CAPABILITIES(/obj/effect/landmark/costume/gladiator)
	configure(loot(all = list(/obj/item/clothing/under/gladiator, /obj/item/clothing/head/helmet/gladiator)))
/obj/effect/landmark/costume/madscientist
CAPABILITIES(/obj/effect/landmark/costume/madscientist)
	configure(loot(
		all = list(
			/obj/item/clothing/under/suit_jacket/green,
			/obj/item/clothing/head/flatcap,
			VARIANT(/obj/item/clothing/suit/storage/toggle/labcoat/mad),
			/obj/item/clothing/glasses/gglasses)))
/obj/effect/landmark/costume/elpresidente
CAPABILITIES(/obj/effect/landmark/costume/elpresidente)
	configure(loot(
		all = list(
			/obj/item/clothing/under/suit_jacket/green,
			/obj/item/clothing/head/flatcap,
			/obj/item/clothing/mask/smokable/cigarette/cigar/havana,
			/obj/item/clothing/shoes/boots/jackboots)))
/obj/effect/landmark/costume/nyangirl
CAPABILITIES(/obj/effect/landmark/costume/nyangirl)
	configure(loot(all = list(/obj/item/clothing/under/schoolgirl, /obj/item/clothing/head/kitty)))
/obj/effect/landmark/costume/maid
CAPABILITIES(/obj/effect/landmark/costume/maid)
	configure(loot(
		all = list(
			/obj/item/clothing/under/skirt,
			loot_sub(1, list(/obj/item/clothing/head/beret, /obj/item/clothing/head/rabbitears)),
			/obj/item/clothing/glasses/sunglasses/blindfold)))
/obj/effect/landmark/costume/butler
CAPABILITIES(/obj/effect/landmark/costume/butler)
	configure(loot(all = list(/obj/item/clothing/accessory/wcoat, /obj/item/clothing/under/suit_jacket, /obj/item/clothing/head/that)))
/obj/effect/landmark/costume/scratch
CAPABILITIES(/obj/effect/landmark/costume/scratch)
	configure(loot(all = list(/obj/item/clothing/gloves/white, /obj/item/clothing/shoes/white, /obj/item/clothing/under/scratch, /loot/costume/cueball)))
/obj/effect/landmark/costume/highlander
CAPABILITIES(/obj/effect/landmark/costume/highlander)
	configure(loot(all = list(/obj/item/clothing/under/kilt, /obj/item/clothing/head/beret)))
/obj/effect/landmark/costume/prig
CAPABILITIES(/obj/effect/landmark/costume/prig)
	configure(loot(
		all = list(
			/obj/item/clothing/accessory/wcoat,
			/obj/item/clothing/glasses/monocle,
			loot_sub(1, list(/obj/item/clothing/head/bowler, /obj/item/clothing/head/that)),
			/obj/item/clothing/shoes/black,
			/obj/item/cane,
			VARIANT(/obj/item/clothing/under/sl_suit),
			/obj/item/clothing/mask/fakemoustache)))
/obj/effect/landmark/costume/plaguedoctor
CAPABILITIES(/obj/effect/landmark/costume/plaguedoctor)
	configure(loot(all = list(/obj/item/clothing/suit/bio_suit/plaguedoctorsuit, /obj/item/clothing/head/plaguedoctorhat)))
/obj/effect/landmark/costume/nightowl
CAPABILITIES(/obj/effect/landmark/costume/nightowl)
	configure(loot(all = list(VARIANT(/obj/item/clothing/under/owl), /obj/item/clothing/mask/gas/owl_mask)))
/obj/effect/landmark/costume/waiter
CAPABILITIES(/obj/effect/landmark/costume/waiter)
	configure(loot(
		all = list(
			VARIANT(/obj/item/clothing/under/waiter),
			loot_sub(1, list(/obj/item/clothing/head/kitty, /obj/item/clothing/head/rabbitears)),
			/obj/item/clothing/suit/storage/apron)))
/obj/effect/landmark/costume/pirate
CAPABILITIES(/obj/effect/landmark/costume/pirate)
	configure(loot(
		all = list(
			/obj/item/clothing/under/pirate,
			/obj/item/clothing/suit/pirate,
			loot_sub(1, list(/obj/item/clothing/head/pirate, /obj/item/clothing/head/bandana)),
			/obj/item/clothing/glasses/eyepatch)))
/obj/effect/landmark/costume/commie
CAPABILITIES(/obj/effect/landmark/costume/commie)
	configure(loot(all = list(VARIANT(/obj/item/clothing/under/soviet), /obj/item/clothing/head/ushanka)))
/obj/effect/landmark/costume/imperium_monk
CAPABILITIES(/obj/effect/landmark/costume/imperium_monk)
	configure(loot(all = list(/obj/item/clothing/suit/imperium_monk, /loot/costume/cyborg_mask)))
/obj/effect/landmark/costume/holiday_priest
CAPABILITIES(/obj/effect/landmark/costume/holiday_priest)
	configure(loot(all = list(/obj/item/clothing/suit/holidaypriest)))
/obj/effect/landmark/costume/marisawizard
CAPABILITIES(/obj/effect/landmark/costume/marisawizard)
	configure(loot(all = list(/obj/item/clothing/head/wizard/marisa, /obj/item/clothing/suit/wizrobe/marisa)))
/obj/effect/landmark/costume/marisawizard/fake
CAPABILITIES(/obj/effect/landmark/costume/marisawizard/fake)
	configure(loot(all = list(/obj/item/clothing/head/wizard/marisa/fake, /obj/item/clothing/suit/wizrobe/marisa/fake)))
/obj/effect/landmark/costume/cutewitch
CAPABILITIES(/obj/effect/landmark/costume/cutewitch)
	configure(loot(all = list(/obj/item/clothing/under/sundress, /obj/item/clothing/head/witchwig, /obj/item/staff/broom)))
/obj/effect/landmark/costume/fakewizard
CAPABILITIES(/obj/effect/landmark/costume/fakewizard)
	configure(loot(all = list(/obj/item/clothing/suit/wizrobe/fake, /obj/item/clothing/head/wizard/fake, /obj/item/staff)))
/obj/effect/landmark/costume/sexyclown
CAPABILITIES(/obj/effect/landmark/costume/sexyclown)
	configure(loot(all = list(/obj/item/clothing/mask/gas/sexyclown, /obj/item/clothing/under/sexyclown)))
/obj/effect/landmark/costume/sexymime
CAPABILITIES(/obj/effect/landmark/costume/sexymime)
	configure(loot(all = list(/obj/item/clothing/mask/gas/sexymime, /obj/item/clothing/under/sexymime)))

/// Marks the bottom left of the testing zone.
/// In landmarks.dm and not unit_test.dm so it is always active in the mapping tools.
/obj/effect/landmark/unit_test_bottom_left
	name = "unit test zone bottom left"

/// Marks the top right of the testing zone.
/// In landmarks.dm and not unit_test.dm so it is always active in the mapping tools.
/obj/effect/landmark/unit_test_top_right
	name = "unit test zone top right"

/obj/effect/landmark
	var/abductor = 0 as num

/obj/effect/landmark/wildlife
	name = "wildlife"
	var/wildlife_type = 2 as num		//1 for water, 2 for land; thats all for now


/obj/effect/landmark/proc/record_named_coordinate() as null
	// A subtype placed with a coordinate-only name still records (it stays: its type has work).
	var/list/registry /*: list(/atom|/turf) */ = landmark_coordinate_registry(name)
	if(registry)
		registry += loc

/obj/effect/landmark/proc/record_special_coordinates() as null
	switch(name)
		if("Holding Facility")
			var/turf/marker_turf = get_turf(src)
			LAZYADD(GLOB.holdingfacility, marker_turf) // a turf, never deleted (the landmark sits on it)
		if("tdome1")
			var/turf/marker_turf = get_turf(src)
			LAZYADD(GLOB.tdome1, marker_turf) // a turf, never deleted (the landmark sits on it)
		if("tdome2")
			var/turf/marker_turf = get_turf(src)
			LAZYADD(GLOB.tdome2, marker_turf) // a turf, never deleted (the landmark sits on it)
		if("tdomeadmin")
			var/turf/marker_turf = get_turf(src)
			LAZYADD(GLOB.tdomeadmin, marker_turf) // a turf, never deleted (the landmark sits on it)
		if("tdomeobserve")
			var/turf/marker_turf = get_turf(src)
			LAZYADD(GLOB.tdomeobserve, marker_turf) // a turf, never deleted (the landmark sits on it)
