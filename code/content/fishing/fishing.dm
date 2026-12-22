/*
 * Fishing! Contains normal fishing rods and nets.
 */

GLOBAL_LIST_INIT(generic_fishing_rare_list, list( //: list(path = num)
		/mob/living/simple_mob/animal/passive/fish/solarfish = 1,
		/mob/living/simple_mob/animal/passive/fish/icebass = 5,
		/mob/living/simple_mob/animal/passive/fish/koi = 3
		))

GLOBAL_LIST_INIT(generic_fishing_uncommon_list, list( //: list(path = num)
		/mob/living/simple_mob/animal/passive/fish/salmon = 6,
		/mob/living/simple_mob/animal/passive/fish/pike = 10,
		/mob/living/simple_mob/animal/passive/fish/javelin = 3,
		/mob/living/simple_mob/animal/passive/crab/sif = 1
		))

GLOBAL_LIST_INIT(generic_fishing_common_list, list( //: list(path = num)
		/mob/living/simple_mob/animal/passive/fish/bass = 10,
		/mob/living/simple_mob/animal/passive/fish/trout = 8,
		/mob/living/simple_mob/animal/passive/fish/perch = 6,
		/mob/living/simple_mob/animal/passive/fish/murkin = 8,
		/mob/living/simple_mob/animal/passive/fish/rockfish = 5,
		/mob/living/simple_mob/animal/passive/crab = 1
		))

GLOBAL_LIST_INIT(generic_fishing_junk_list, list( //: list(path = num)
		/obj/item/clothing/shoes/boots/cowboy = 1,
		/obj/random/fishing_junk = 10
		))

GLOBAL_LIST_INIT(generic_fishing_pool_list, list( //: list(path = num)
		/obj/item/bikehorn/rubberducky = 5,
		/obj/item/toy/plushie/carp = 20,
		/obj/random/junk = 80,
		/obj/random/trash = 80,
		/obj/item/spacecash/c1 = 10,
		/obj/item/spacecash/c5 = 3,
		/obj/item/spacecash/c10 = 2,
		/obj/item/spacecash/c100 = 1
		))

#define FISHING_RARE     "rare"
#define FISHING_UNCOMMON "uncommon"
#define FISHING_COMMON   "common"
#define FISHING_JUNK     "junk"
#define FISHING_NOTHING  "nothing"

GLOBAL_LIST_INIT(generic_fishing_chance_list, list(FISHING_RARE = 5, FISHING_UNCOMMON = 15, FISHING_COMMON = 30, FISHING_JUNK = 30, FISHING_NOTHING = 40)) //: list(text = num)

/turf/simulated/floor/water
	var/has_fish = TRUE as num //If the water has fish or not.

	var/list/rare_fish_list /* Rare list. */ //: list(path = num)

	var/list/uncommon_fish_list /* Uncommon list. */ //: list(path = num)

	var/list/common_fish_list /* Common list. */ //: list(path = num)

	var/list/junk_list /* Junk item list. */ //: list(path = num)

	var/list/fishing_loot /* Chance list. */ //: list(text = num)

	var/fishing_cooldown = 30 SECONDS as num
	COOLDOWN_DECLARE(fishing_cooldown_until)

	var/fish_type //: path /atom/movable
	var/min_fishing_time = 30 as num	// Time in seconds.
	var/max_fishing_time = 90 as num


/turf/simulated/floor/water/proc/handle_fish() as null	// Subtypes should over-ride this, and supply their own GLOB lists for maximum Mix and Match power.
	if(has_fish)
		rare_fish_list = GLOB.generic_fishing_rare_list
		uncommon_fish_list = GLOB.generic_fishing_uncommon_list
		common_fish_list = GLOB.generic_fishing_common_list
		junk_list = GLOB.generic_fishing_junk_list
		fishing_loot = GLOB.generic_fishing_chance_list

/turf/simulated/floor/water/pool
	has_fish = FALSE

/turf/simulated/floor/water/deep/pool
	has_fish = TRUE

/turf/simulated/floor/water/deep/pool/handle_fish()
	if(has_fish)
		rare_fish_list = GLOB.generic_fishing_pool_list
		uncommon_fish_list = GLOB.generic_fishing_pool_list
		common_fish_list = GLOB.generic_fishing_pool_list
		junk_list = GLOB.generic_fishing_pool_list
		fishing_loot = GLOB.generic_fishing_chance_list


/// Explosive fishing: a blast may kill a fish and float it up.
/turf/simulated/floor/water/proc/explosive_fishing(datum/act/A) as null
	var/datum/notice/hit/explosion/N = A
	var/datum/damage_packet/packet = N.packet
	if(prob(5 * packet.severity))
		pick_fish()
		if(fish_type)
			var/fished = new fish_type(get_turf(src))
			if(isliving(fished))
				var/mob/living/L = fished
				L.death()
	has_fish = FALSE

/turf/simulated/floor/water/proc/pick_fish() as null
	if(has_fish)
		var/table = pickweight(fishing_loot)
		if(table == FISHING_RARE && rare_fish_list.len)
			fish_type = pickweight(rare_fish_list)
		else if(table == FISHING_UNCOMMON && uncommon_fish_list.len)
			fish_type = pickweight(uncommon_fish_list)
		else if(table == FISHING_COMMON && common_fish_list.len)
			fish_type = pickweight(common_fish_list)
		else if(table == FISHING_JUNK && junk_list.len)
			fish_type = pickweight(junk_list)
		else
			fish_type = null
	else
		fish_type = null

MSG_DEF_SELF(fishing/no_line, span_notice("It is hard to go fishing without any line!"))
MSG_DEF_SELF(fishing/already_cast, span_notice("You can only cast one line at a time!"))

/// A fishing rod cast into water that has fish (the "water_fishing" op in water.dm): the line must be strung and not already out. Spec in water.dm.
/turf/simulated/floor/water/proc/fishing_cast(datum/act/op/A) /*returns: path*/
	var/obj/item/material/fishing_rod/R = A.held
	if(!R.strung)
		return MSG(fishing/no_line)
	if(R.cast)
		return MSG(fishing/already_cast)
	play_sfx(src, SFX_EFFECTS_SLOSH, 0.2, extrarange = 5)
	to_chat(A.actor, "You cast \the [R.name] into \the [src].")
	R.cast = TRUE

/// How long the line stays in the water before something bites.
/turf/simulated/floor/water/proc/fishing_wait_time(datum/act/op/A) as num
	var/obj/item/material/fishing_rod/R = A.held
	return rand(min_fishing_time SECONDS,max_fishing_time SECONDS) * tooling_of(R).speed

/// A line in the water until something bites; the water is busy meanwhile.
/turf/simulated/floor/water/proc/fishing_ended(datum/act/op/A) as null
	var/obj/item/material/fishing_rod/R = A.held
	if(R)
		R.cast = FALSE

/turf/simulated/floor/water/proc/fishing_done(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/material/fishing_rod/R = A.held
	var/obj/item/P = R
	play_sfx(src, SFX_EFFECTS_SLOSH, 0.2, extrarange = 5)
	to_chat(user,span_notice("You feel a tug and begin pulling!"))
	if(COOLDOWN_FINISHED(src, fishing_cooldown_until))
		pick_fish()
		COOLDOWN_START(src, fishing_cooldown_until, fishing_cooldown)
	else
		fish_type = null
		if(prob(3))	// No fish left here..
			has_fish = FALSE
	//List of possible outcomes.
	if(!fish_type)
		to_chat(user,span_filter_notice("You caught... nothing. How sad."))
	else
		var/fished = new fish_type(get_turf(user))
		if(isliving(fished))
			R.consume_bait()
			var/mob/living/L = fished
			if(prob(rand(MOB_EFFECTIVE_CLASS(L)) + 10) && R.line_break)
				R.set_strung(FALSE)
				user.visible_message(span_danger("\The [R]'s string snaps!"), chat_type = MESSAGE_TYPE_WARNING)
			if(prob(33))	// Dead on hook. Good for food, not so much for live catch.
				L.death()
		to_chat(user,span_notice("You fish out \the [fished] from the water with [P.name]!"))
	fishing_ended(A)

/obj/random/fishing_junk
	name = "junk"
	desc = "This is a random fishing junk item."
	icon = 'icons/obj/storage.dmi'
	icon_state = "red"

CAPABILITIES(/obj/random/fishing_junk)
	loot(
		table = list(
			/obj/random/toy = 60,
			/obj/random/maintenance/engineering = 50,
			/obj/random/maintenance/clean = 40,
			/obj/random/maintenance/security = 40,
			/obj/random/maintenance/research = 40,
			/obj/structure/closet/crate/secure/loot = 30,
			/obj/random/bomb_supply = 30,
			/obj/random/powercell = 30,
			/obj/random/tech_supply/component = 30,
			/obj/random/unidentified_medicine/old_medicine = 30,
			/obj/random/plushie = 30,
			/obj/random/contraband = 20,
			/obj/random/coin = 20,
			/obj/random/medical = 15,
			/obj/random/unidentified_medicine/fresh_medicine = 15,
			/obj/random/action_figure = 15,
			/obj/random/plushielarge = 15,
			/obj/random/firstaid = 10,
			/obj/random/tool/powermaint = 5,
			/obj/random/unidentified_medicine/combat_medicine = 1,
			/obj/random/tool/alien = 1,
			/obj/random/handgun = 1,
			/mob/living/simple_mob/animal/sif/hooligan_crab = 1))

#undef FISHING_RARE
#undef FISHING_UNCOMMON
#undef FISHING_COMMON
#undef FISHING_JUNK
#undef FISHING_NOTHING


#define FISHING_RARE     "rare"
#define FISHING_UNCOMMON "uncommon"
#define FISHING_COMMON   "common"
#define FISHING_JUNK     "junk"
#define FISHING_NOTHING  "nothing"

GLOBAL_LIST_INIT(indoor_fishing_chance_list, list(FISHING_RARE = 5, FISHING_UNCOMMON = 20, FISHING_COMMON = 30, FISHING_JUNK = 5, FISHING_NOTHING = 50)) //: list(text = num)
GLOBAL_LIST_INIT(indoor_fishing_junk_list, list( //: list(path = num)
		/obj/random/junk = 15,
		/obj/random/maintenance/clean = 1
		))

/turf/simulated/floor/water/indoors
	oxygen = MOLES_O2STANDARD
	nitrogen = MOLES_N2STANDARD
	initial_temperature = T20C
	min_fishing_time = 33
	max_fishing_time = 99

/turf/simulated/floor/water/indoors/handle_fish()
	if(has_fish)
		rare_fish_list = GLOB.generic_fishing_rare_list
		uncommon_fish_list = GLOB.generic_fishing_uncommon_list
		common_fish_list = GLOB.generic_fishing_common_list
		junk_list = GLOB.indoor_fishing_junk_list
		fishing_loot = GLOB.indoor_fishing_chance_list

/turf/simulated/floor/water/deep/indoors
	oxygen = MOLES_O2STANDARD
	nitrogen = MOLES_N2STANDARD
	initial_temperature = T20C
	min_fishing_time = 33
	max_fishing_time = 99

/turf/simulated/floor/water/deep/indoors/handle_fish()
	if(has_fish)
		rare_fish_list = GLOB.generic_fishing_rare_list
		uncommon_fish_list = GLOB.generic_fishing_uncommon_list
		common_fish_list = GLOB.generic_fishing_common_list
		junk_list = GLOB.indoor_fishing_junk_list
		fishing_loot = GLOB.indoor_fishing_chance_list

// Ocean fishing
GLOBAL_LIST_INIT(ocean_fishing_chance_list, list(FISHING_RARE = 5, FISHING_UNCOMMON = 20, FISHING_COMMON = 30, FISHING_JUNK = 40, FISHING_NOTHING = 5)) /* the ocean is teeming with life... and junk */ //: list(text = num)
GLOBAL_LIST_INIT(ocean_fishing_rare_list, list( //: list(path = num)
		/mob/living/simple_mob/animal/passive/fish/solarfish = 1,
		/mob/living/simple_mob/animal/passive/fish/measelshark = 10
		))

GLOBAL_LIST_INIT(ocean_fishing_uncommon_list, list( //: list(path = num)
		/mob/living/simple_mob/animal/passive/crab/sif = 1,
		/obj/item/reagent_containers/food/snacks/sliceable/monkfish = 10
		))

GLOBAL_LIST_INIT(ocean_fishing_common_list, list( //: list(path = num)
		/mob/living/simple_mob/animal/passive/fish/rockfish = 5,
		/mob/living/simple_mob/animal/passive/crab = 1,
		/obj/item/reagent_containers/food/snacks/cuttlefish = 10,
		/obj/item/reagent_containers/food/snacks/lobster = 8
		))


/turf/simulated/floor/water/deep/ocean
	min_fishing_time = 20
	max_fishing_time = 80

/turf/simulated/floor/water/deep/ocean/handle_fish()
	if(has_fish)
		rare_fish_list = GLOB.ocean_fishing_rare_list
		uncommon_fish_list = GLOB.ocean_fishing_uncommon_list
		common_fish_list = GLOB.ocean_fishing_common_list
		junk_list = GLOB.generic_fishing_junk_list
		fishing_loot = GLOB.ocean_fishing_chance_list


#undef FISHING_RARE
#undef FISHING_UNCOMMON
#undef FISHING_COMMON
#undef FISHING_JUNK
#undef FISHING_NOTHING
