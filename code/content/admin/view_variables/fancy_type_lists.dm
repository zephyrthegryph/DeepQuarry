/proc/make_types_fancy(list/types /*: list(path) */) as /list /*returns: list(text = path)*/
	if (ispath(types))
		types = list(types)
	. = list()
	for(var/type in types)
		var/typename = "[type]"
		var/static/list/TYPES_SHORTCUTS /*: list(path = text) */ = list(
			/obj/effect/decal/cleanable = "CLEANABLE",
			/obj/item/radio/headset = "HEADSET",
			/obj/item/clothing/head/helmet/space = "SPESSHELMET",
			/obj/item/book/manual = "MANUAL",
			/obj/item/reagent_containers/food/drinks = "DRINK",
			/obj/item/reagent_containers/food = "FOOD",
			/obj/item/reagent_containers = "REAGENT_CONTAINERS",
			/obj/machinery/atmospherics = "ATMOS_MECH",
			/obj/machinery/portable_atmospherics = "PORT_ATMOS",
			/obj/item/mecha_parts/mecha_equipment/weapon/ballistic/missile_rack = "MECHA_MISSILE_RACK",
			/obj/item/mecha_parts/mecha_equipment = "MECHA_EQUIP",
			/obj/item/organ = "ORGAN",
			/obj/item = "ITEM",
			/obj/machinery = "MACHINERY",
			/obj/effect = "EFFECT",
			/obj = "O",
			/datum = "D",
			/turf/simulated/wall = "S-WALL",
			/turf/simulated/floor = "S-FLOOR",
			/turf/simulated = "SIMULATED",
			/turf/open/fixed/wall = "US-WALL",
			/turf/open/fixed/floor = "US-FLOOR",
			/turf/open/fixed = "UNSIMULATED",
			/turf = "T",
			/mob/living/carbon = "CARBON",
			/mob/living/simple_mob = "SIMPLE",
			/mob/living = "LIVING",
			/mob = "M"
		)
		for (var/tn in TYPES_SHORTCUTS)
			if (copytext(typename,1, length("[tn]/")+1)=="[tn]/" /*findtextEx(typename,"[tn]/",1,2)*/ )
				typename = TYPES_SHORTCUTS[tn]+copytext(typename,length("[tn]/"))
				break
		.[typename] = type

/proc/build_get_fancy_list_of_atom_types() as /list /*returns: list(text = path)*/
	var/list/pre_generated_list /*: list(text = path) */
	pre_generated_list = make_types_fancy(typesof(/atom))
	return pre_generated_list

/proc/build_get_fancy_list_of_datum_types() as /list /*returns: list(text = path)*/
	var/list/pre_generated_list /*: list(text = path) */
	pre_generated_list = make_types_fancy(sortList(typesof(/datum) - typesof(/atom)))
	return pre_generated_list
