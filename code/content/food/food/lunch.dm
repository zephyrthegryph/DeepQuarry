/// Each table is built on first use. The chooser sees display names as keys.
/// Food choices map to item paths and drink ingredients map to reagent IDs.
GLOBAL_TABLE(lunchables_lunches, GLOBAL_PROC_REF(build_lunchables_lunches)) //: list(text = list(text = path /obj/item))

/proc/lunchables_lunches() as /list /*returns: list(text = path /obj/item)*/
	return GLOBAL_TABLE_GET(lunchables_lunches)

/proc/build_lunchables_lunches() as /list /*returns: list(text = path /obj/item)*/
	return init_lunchable_list(list(
		/obj/item/reagent_containers/food/snacks/sandwich,
		/obj/item/reagent_containers/food/snacks/slice/meatbread/filled,
		/obj/item/reagent_containers/food/snacks/slice/tofubread/filled,
		/obj/item/reagent_containers/food/snacks/slice/creamcheesebread/filled,
		/obj/item/reagent_containers/food/snacks/slice/margherita/filled,
		/obj/item/reagent_containers/food/snacks/slice/meatpizza/filled,
		/obj/item/reagent_containers/food/snacks/slice/mushroompizza/filled,
		/obj/item/reagent_containers/food/snacks/slice/vegetablepizza/filled,
		/obj/item/reagent_containers/food/snacks/pineappleslice/filled,
		/obj/item/reagent_containers/food/snacks/tastybread,
		/obj/item/reagent_containers/food/snacks/bagelplain,
		/obj/item/reagent_containers/food/snacks/bagelsunflower,
		/obj/item/reagent_containers/food/snacks/bagelcheese,
		/obj/item/reagent_containers/food/snacks/bagelraisin,
		/obj/item/reagent_containers/food/snacks/bagelpoppy,
		/obj/item/reagent_containers/food/snacks/croissant,
		/obj/item/reagent_containers/food/snacks/corn_dog,
		/obj/item/reagent_containers/food/snacks/liquidfood,
		/obj/item/reagent_containers/food/snacks/liquidprotein,
		/obj/item/reagent_containers/food/snacks/liquidvitamin,
		/obj/item/reagent_containers/food/snacks/jellysandwich/cherry,
		/obj/item/reagent_containers/food/snacks/tossedsalad,
		/obj/item/reagent_containers/food/snacks/rosesalad,
		/obj/item/reagent_containers/food/snacks/boiledegg,
		/obj/item/reagent_containers/food/snacks/locust_cooked,
		/obj/item/reagent_containers/food/snacks/spicedmeatbun,
		/obj/item/reagent_containers/food/snacks/quicheslice/filled,
		/obj/item/reagent_containers/hypospray/autoinjector/biginjector/glucose,
		/obj/item/reagent_containers/food/snacks/packaged/sausageroll,
		/obj/item/reagent_containers/food/snacks/packaged/pasty,
		/obj/item/reagent_containers/food/snacks/packaged/scotchegg,
		/obj/item/reagent_containers/food/snacks/packaged/porkpie
	))

GLOBAL_TABLE(lunchables_snacks, GLOBAL_PROC_REF(build_lunchables_snacks)) //: list(text = list(text = path /obj/item))

/proc/lunchables_snacks() as /list /*returns: list(text = path /obj/item)*/
	return GLOBAL_TABLE_GET(lunchables_snacks)

/proc/build_lunchables_snacks() as /list /*returns: list(text = path /obj/item)*/
	return init_lunchable_list(list(
		/obj/item/reagent_containers/food/snacks/donut/plain/jelly,
		/obj/item/reagent_containers/food/snacks/donut/plain/jelly/cherryjelly,
		/obj/item/reagent_containers/food/snacks/muffin,
		/obj/item/reagent_containers/food/snacks/popcorn,
		/obj/item/reagent_containers/food/snacks/sosjerky,
		/obj/item/reagent_containers/food/snacks/unajerky,
		/obj/item/reagent_containers/food/snacks/no_raisin,
		/obj/item/reagent_containers/food/snacks/packaged/spacetwinkie,
		/obj/item/reagent_containers/food/snacks/cheesiehonkers,
		/obj/item/reagent_containers/food/snacks/poppypretzel,
		/obj/item/reagent_containers/food/snacks/carrotfries,
		/obj/item/reagent_containers/food/snacks/candiedapple,
		/obj/item/reagent_containers/food/snacks/applepie,
		/obj/item/reagent_containers/food/snacks/cherrypie,
		/obj/item/reagent_containers/food/snacks/plumphelmetbiscuit,
		/obj/item/reagent_containers/food/snacks/appletart,
		/obj/item/reagent_containers/food/snacks/slice/carrotcake/filled,
		/obj/item/reagent_containers/food/snacks/slice/cheesecake/filled,
		/obj/item/reagent_containers/food/snacks/slice/plaincake/filled,
		/obj/item/reagent_containers/food/snacks/slice/orangecake/filled,
		/obj/item/reagent_containers/food/snacks/slice/limecake/filled,
		/obj/item/reagent_containers/food/snacks/slice/lemoncake/filled,
		/obj/item/reagent_containers/food/snacks/slice/chocolatecake/filled,
		/obj/item/reagent_containers/food/snacks/slice/birthdaycake/filled,
		/obj/item/reagent_containers/food/snacks/watermelonslice,
		/obj/item/reagent_containers/food/snacks/slice/applecake/filled,
		/obj/item/reagent_containers/food/snacks/slice/pumpkinpie/filled,
		/obj/item/reagent_containers/food/snacks/keylimepieslice/filled,
		/obj/item/reagent_containers/food/snacks/browniesslice/filled,
		/obj/item/reagent_containers/food/snacks/skrellsnacks,
		/obj/item/reagent_containers/food/snacks/mint/admints,
		/obj/item/reagent_containers/food/snacks/roastedpeanuts,
		/obj/item/reagent_containers/food/snacks/sugarcookie,
		/obj/item/reagent_containers/food/snacks/eggroll,
		/obj/item/reagent_containers/food/snacks/fruitsalad,
		/obj/item/reagent_containers/food/snacks/honeybun,
		/obj/item/reagent_containers/food/snacks/custardbun,
		/obj/item/reagent_containers/food/snacks/honeytoast,
		/obj/item/reagent_containers/food/snacks/cookie,
		/obj/item/reagent_containers/food/snacks/fruitbar,
		/obj/item/reagent_containers/food/snacks/semki,
		/obj/item/reagent_containers/food/snacks/salo,
		/obj/item/reagent_containers/food/snacks/weebonuts,
		/obj/item/reagent_containers/food/snacks/ricecake,
		/obj/item/reagent_containers/food/snacks/packaged/lunacake,
		/obj/item/reagent_containers/food/snacks/packaged/darklunacake,
		/obj/item/reagent_containers/food/snacks/packaged/mochicake,
		/obj/item/reagent_containers/food/snacks/packaged/spacetwinkie,
		/obj/item/storage/box/jaffacake,
		/obj/item/storage/box/winegum,
		/obj/item/storage/box/custardcream,
		/obj/item/storage/box/bourbon
	))

GLOBAL_TABLE(lunchables_drinks, GLOBAL_PROC_REF(build_lunchables_drinks)) //: list(text = list(text = path /obj/item))

/proc/lunchables_drinks() as /list /*returns: list(text = path /obj/item)*/
	return GLOBAL_TABLE_GET(lunchables_drinks)

/proc/build_lunchables_drinks() as /list /*returns: list(text = path /obj/item)*/
	return init_lunchable_list(list(
		/obj/item/reagent_containers/food/drinks/cans/cola,
		/obj/item/reagent_containers/food/drinks/cans/waterbottle,
		/obj/item/reagent_containers/food/drinks/cans/decaf_cola,
		/obj/item/reagent_containers/food/drinks/cans/space_mountain_wind,
		/obj/item/reagent_containers/food/drinks/cans/dr_gibb,
		/obj/item/reagent_containers/food/drinks/cans/dr_gibb_diet,
		/obj/item/reagent_containers/food/drinks/cans/starkist,
		/obj/item/reagent_containers/food/drinks/cans/starkistdecaf,
		/obj/item/reagent_containers/food/drinks/cans/space_up,
		/obj/item/reagent_containers/food/drinks/cans/lemon_lime,
		/obj/item/reagent_containers/food/drinks/cans/iced_tea,
		/obj/item/reagent_containers/food/drinks/cans/grape_juice,
		/obj/item/reagent_containers/food/drinks/cans/tonic,
		/obj/item/reagent_containers/food/drinks/cans/sodawater,
		/obj/item/reagent_containers/food/drinks/cans/gingerale,
		/obj/item/reagent_containers/food/drinks/cans/root_beer,
		/obj/item/reagent_containers/food/drinks/cans/sarsaparilla,
		/obj/item/reagent_containers/food/drinks/cans/straw_cola,
		/obj/item/reagent_containers/food/drinks/cans/apple_cola,
		/obj/item/reagent_containers/food/drinks/cans/lemon_cola,
		/obj/item/reagent_containers/food/drinks/cans/nukie_peach,
		/obj/item/reagent_containers/food/drinks/cans/nukie_pear,
		/obj/item/reagent_containers/food/drinks/cans/nukie_cherry,
		/obj/item/reagent_containers/food/drinks/cans/nukie_melon,
		/obj/item/reagent_containers/food/drinks/cans/nukie_banana,
		/obj/item/reagent_containers/food/drinks/cans/nukie_rose,
		/obj/item/reagent_containers/food/drinks/cans/nukie_lemon,
		/obj/item/reagent_containers/food/drinks/cans/nukie_fruit
	))

GLOBAL_TABLE(lunchables_drink_reagents, GLOBAL_PROC_REF(build_lunchables_drink_reagents)) //: list(text = list(text = text))

/proc/lunchables_drink_reagents() as /list /*returns: list(text = text)*/
	return GLOBAL_TABLE_GET(lunchables_drink_reagents)

/proc/build_lunchables_drink_reagents() as /list /*returns: list(text = text)*/
	return init_lunchable_reagent_list(list(
		/datum/reagent/drink/nothing,
		/datum/reagent/drink/doctor_delight,
		/datum/reagent/drink/dry_ramen,
		/datum/reagent/drink/hell_ramen,
		/datum/reagent/drink/hot_ramen,
		/datum/reagent/drink/soda/nuka_cola,
		/datum/reagent/drink/coffee/nukie/mega,
		/datum/reagent/drink/coffee/nukie/mega/sight,
		/datum/reagent/drink/coffee/nukie/mega/heart,
		/datum/reagent/drink/coffee/nukie/mega/nega,
		/datum/reagent/drink/coffee/nukie/mega/shock,
		/datum/reagent/drink/coffee/nukie/mega/fast,
		/datum/reagent/drink/coffee/nukie/mega/high,
		/datum/reagent/drink/coffee/nukie/mega/shrink,
		/datum/reagent/drink/coffee/nukie/mega/grow
	), /datum/reagent/drink)

GLOBAL_TABLE(lunchables_ethanol_reagents, GLOBAL_PROC_REF(build_lunchables_ethanol_reagents)) //: list(text = list(text = text))

/proc/lunchables_ethanol_reagents() as /list /*returns: list(text = text)*/
	return GLOBAL_TABLE_GET(lunchables_ethanol_reagents)

/proc/build_lunchables_ethanol_reagents() as /list /*returns: list(text = text)*/
	return init_lunchable_reagent_list(list(
		/datum/reagent/ethanol/acid_spit,
		/datum/reagent/ethanol/atomicbomb,
		/datum/reagent/ethanol/beepsky_smash,
		/datum/reagent/ethanol/coffee,
		/datum/reagent/ethanol/hippies_delight,
		/datum/reagent/ethanol/hooch,
		/datum/reagent/ethanol/thirteenloko,
		/datum/reagent/ethanol/manhattan_proj,
		/datum/reagent/ethanol/neurotoxin,
		/datum/reagent/ethanol/pwine,
		/datum/reagent/ethanol/threemileisland,
		/datum/reagent/ethanol/toxins_special,
		/datum/reagent/ethanol/voxdelight,
		/datum/reagent/ethanol/soemmerfire,
		/datum/reagent/ethanol/slimeshot
	), /datum/reagent/ethanol)

/proc/init_lunchable_list(list/lunches /*: list(path /obj/item) */) as /list /*returns: list(text = path /obj/item)*/
	. = list()
	for(var/obj/item/O /*: path /obj/item */ as anything in lunches)
		var/name = strip_improper(initial(O.name))
		.[name] = O
	return sortAssoc(.)

/proc/init_lunchable_reagent_list(list/banned_reagents /*: list(path /datum/reagent) */, reagent_types /*: path /datum/reagent */) as /list /*returns: list(text = text)*/
	. = list()
	for(var/reagent_type in subtypesof(reagent_types))
		if(reagent_type in banned_reagents)
			continue
		var/datum/reagent/reagent /*: path /datum/reagent */ = reagent_type
		.[initial(reagent.name)] = initial(reagent.id)
	return sortAssoc(.)
