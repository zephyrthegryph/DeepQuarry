/obj/item/ore
	desc = "A lump of ore. The material processor smelts it into sheets."
	name = "small rock"
	icon = 'icons/obj/mining.dmi'
	icon_state = "ore2"
	w_class = ITEMSIZE_SMALL
	var/datum/geosample/geologic_data
	var/material as text|null
	/// The vein this ore lies in (the level and the eight-tile block it was found in, and its kind): one vein carries one set of rolled traces, found when the ore is
	/// ground or smelted (trace_roll(), code/domains/world_model/reagents/trace_sources.dm). Hidden until assayed.
	var/lot_key as text|null

CAPABILITIES(/obj/item/ore)
	setup(PROC_REF(assign_lot))
	extend(/datum/act/hit/generic, instead(then(PROC_REF(smashed_by))))
	configure(item_handling(randpixel = 8))
	owns_one(nameof(geologic_data), /datum/geosample)
	rolls(ROLL_PIXEL, PIXEL_JITTER(PROC_REF(randpixel_range)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))

/// The vein this ore came out of, named by where it lies: a lot of its own for the traces.
/obj/item/ore/proc/assign_lot() as null
	var/turf/here = get_turf(src)
	lot_key = here ? "vein [here.z]:[round(here.x / 8)]:[round(here.y / 8)] [material]" : "loose [material]"

/// The source this ore's traces are rolled as: the material it smelts to, else the reagent it grinds to, else its own name.
/obj/item/ore/proc/trace_source_id() as text
	var/datum/ore/data = GLOB.ore_data[material]
	return data?.smelts_to || data?.reagent || material

/obj/item/ore/archeology_debris
	name = "rocky debris"
	desc = "Leftover rocky debris from digging."

/obj/item/ore/uranium
	name = "pitchblende"
	icon_state = "ore_uranium"
	material = ORE_URANIUM

/obj/item/ore/iron
	name = ORE_HEMATITE
	icon_state = "ore_iron"
	material = ORE_HEMATITE

/obj/item/ore/coal
	name = "raw carbon"
	icon_state = "ore_coal"
	material = ORE_CARBON

/obj/item/ore/marble
	name = "recrystallized carbonate"
	icon_state = "ore_marble"
	material = ORE_MARBLE

/obj/item/ore/glass
	name = ORE_SAND
	icon_state = "ore_glass"
	material = ORE_SAND

CAPABILITIES(/obj/item/ore/glass)
	configure(item_worn(slots = SLOT_HOLSTER))

// POCKET SAND!
/obj/item/ore/glass/throw_impact(atom/hit_atom)
	..()
	var/mob/living/carbon/human/H = hit_atom
	if(istype(H) && H.has_eyes() && prob(85))
		to_chat(H, span_danger("Some of \the [src] gets in your eyes!"), type = MESSAGE_TYPE_WARNING)
		H.status_at_least(STAT_BLINDED, 5)
		H.status_adjust(STAT_BLURRY, 10)
		after(src, 0.1 SECONDS, PROC_REF(scatter_if_dropped))


/obj/item/ore/phoron
	name = "phoron crystals"
	icon_state = "ore_phoron"
	material = ORE_PHORON

/obj/item/ore/silver
	name = "native silver ore"
	icon_state = "ore_silver"
	material = ORE_SILVER

/obj/item/ore/gold
	name = "native gold ore"
	icon_state = "ore_gold"
	material = ORE_GOLD

/obj/item/ore/diamond
	name = "diamonds"
	icon_state = "ore_diamond"
	material = ORE_DIAMOND

/obj/item/ore/osmium
	name = "raw platinum"
	icon_state = "ore_platinum"
	material = ORE_PLATINUM

/obj/item/ore/hydrogen
	name = "raw hydrogen"
	icon_state = "ore_hydrogen"
	material = ORE_MHYDROGEN

/obj/item/ore/verdantium
	name = "verdantite dust"
	icon_state = "ore_verdantium"
	material = ORE_VERDANTIUM

// POCKET ... Crystal dust.
/obj/item/ore/verdantium/throw_impact(atom/hit_atom)
	..()
	var/mob/living/carbon/human/H = hit_atom
	if(istype(H) && H.has_eyes() && prob(85))
		to_chat(H, span_danger("Some of \the [src] gets in your eyes!"), type = MESSAGE_TYPE_WARNING)
		H.status_at_least(STAT_BLINDED, 10)
		H.status_adjust(STAT_BLURRY, 15)
		after(src, 0.1 SECONDS, PROC_REF(scatter_if_dropped))

/obj/item/ore/lead
	name = "lead glance"
	icon_state = "ore_lead"
	material = ORE_LEAD

/obj/item/ore/copper
	name = "raw copper"
	icon_state = "ore_copper"
	material = ORE_COPPER

/obj/item/ore/tin
	name = "raw tin"
	icon_state = "ore_tin"
	material = ORE_TIN

/obj/item/ore/bauxite
	name = "raw bauxite"
	icon_state = "ore_bauxite"
	material = ORE_BAUXITE

/obj/item/ore/rutile
	name = "raw rutile"
	icon_state = "ore_rutile"
	material = ORE_RUTILE

/obj/item/ore/pentlandite
	name = "raw pentlandite"
	icon_state = "ore_iron"
	material = ORE_PENTLANDITE

/obj/item/ore/chromite
	name = "raw chromite"
	icon_state = "ore_rutile"
	material = ORE_CHROMITE

/obj/item/ore/wolframite
	name = "raw wolframite"
	icon_state = "ore_osmium"
	material = ORE_WOLFRAMITE

/obj/item/ore/kaolin
	name = "raw kaolin"
	icon_state = "ore_glass"
	material = ORE_KAOLIN

/obj/item/ore/void_opal
	name = "raw void opal"
	icon_state = "ore_void_opal"
	material = ORE_VOPAL

/obj/item/ore/painite
	name = "raw painite"
	icon_state = "ore_painite"
	material = ORE_PAINITE

/obj/item/ore/quartz
	name = "raw quartz"
	icon_state = "ore_quartz"
	material = ORE_QUARTZ

/obj/item/ore/slag
	name = "Slag"
	desc = "Someone screwed up..."
	icon_state = "slag"
	material = null

/// Old attackby.
/obj/item/ore/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W,/obj/item/core_sampler))
		var/obj/item/core_sampler/C = W
		C.sample_item(src, user)
	else
		return OP_DECLINE
	return OP_PASS

/obj/item/ore/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(M.handle_eat_minerals(src, user))
		return ITEM_INTERACT_SUCCESS
	..()

/obj/item/ore/proc/smashed_by(datum/act/hit/generic/A) as num|text
	var/mob/living/user = A.attacker
	if(user.handle_eat_minerals(src))
		return OP_OK // Allow adminbussed mobs to eat ore if they click it while NOT on help intent.
	return HOOK_DECLINE

/obj/item/ore_chunk
	name = "ore chunk"
	desc = "A conglomerate of ore."
	icon = 'icons/obj/mining_ore.dmi'
	icon_state = "ore2"
	w_class = ITEMSIZE_LARGE
	var/list/stored_ore //: list(text = num)

CAPABILITIES(/obj/item/ore_chunk)
	per_type(nameof(stored_ore), PROC_REF(build_stored_ore), copy_on_write = TRUE)
	configure(item_handling(randpixel = 8))

/obj/item/ore_chunk/examine(mob/user)
	. = ..()

	if(!Adjacent(user)) //Can only check the contents of ore boxes if you can physically reach them.
		return .

	add_fingerprint(user) //You pick it up to look at it.

	. += "It is composed of:"
	var/has_ore = 0
	for(var/ore in stored_ore)
		if(stored_ore[ore] > 0)
			. += "- [stored_ore[ore]] [ore]"
			has_ore = 1
	if(!has_ore)
		. += "Nothing. You should contact a developer."

/// Sand thrown in someone's eyes is gone once it lands.
/obj/item/ore/proc/scatter_if_dropped() as null
	if(isturf(loc))
		consume(src)

/obj/item/ore_chunk/proc/build_stored_ore() as /list /*returns: list(text = num)*/
	return list(
			ORE_SAND = 0,
			ORE_HEMATITE = 0,
			ORE_CARBON = 0,
			ORE_COPPER = 0,
			ORE_TIN = 0,
			ORE_VOPAL = 0,
			ORE_PAINITE = 0,
			ORE_QUARTZ = 0,
			ORE_BAUXITE = 0,
			ORE_PHORON = 0,
			ORE_SILVER = 0,
			ORE_GOLD = 0,
			ORE_MARBLE = 0,
			ORE_URANIUM = 0,
			ORE_DIAMOND = 0,
			ORE_PLATINUM = 0,
			ORE_LEAD = 0,
			ORE_MHYDROGEN = 0,
			ORE_VERDANTIUM = 0,
			ORE_RUTILE = 0)
