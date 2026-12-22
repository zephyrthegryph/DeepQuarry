// Ghost variant.

/obj/structure/ghost_pod/ghost_activated/human
	name = "mysterious cryopod"
	desc = "This is a pod which appears to contain a body."
	icon = 'icons/obj/Cryogenic2.dmi'
	icon_state = "sleeper_1"
	icon_state_opened = "sleeper_0"
	density = FALSE
	ghost_query_type = /datum/ghost_query/stowaway
	anchored = TRUE
	invisibility = INVISIBILITY_OBSERVER

	var/occupant_type = "stowaway" as text

	var/allow_appearance_change = TRUE as num

	var/make_antag = MODE_STOWAWAY as text

	var/start_injured = FALSE as num
	var/spawn_with_emag = TRUE as num

	var/list/clothing_possibilities //: list(path|list(path))

CAPABILITIES(/obj/structure/ghost_pod/ghost_activated/human)
	after_init(0, then(PROC_REF(init_clothing_setup)))

/obj/structure/ghost_pod/ghost_activated/human/proc/init_clothing_setup(datum/act/timer/A) as null
	handle_clothing_setup()


/obj/structure/ghost_pod/ghost_activated/human/proc/handle_clothing_setup() as null
	var/list/outfit_options /*: list(path) */ = list()

	outfit_options |= subtypesof(/obj/item/clothing/under/color)
	outfit_options |= subtypesof(/obj/item/clothing/head/soft)
	outfit_options |= /obj/item/clothing/shoes/black
	outfit_options |= /obj/item/radio/headset
	clothing_possibilities = outfit_options

/obj/structure/ghost_pod/ghost_activated/human/create_occupant(mob/M)
	..()
	var/turf/T = get_turf(src)
	var/mob/living/carbon/human/H = new(src)

	H.injure(INJURY_CELLULAR, rand(1,5), null, src)
	if(M.mind)
		M.mind.transfer_to(H)
	to_chat(M, span_notice("You are a [occupant_type]!"))
	if(make_antag)
		to_chat(M, span_warning("Your intent may not be completely beneficial."))
	bind_player(H, M.ckey, as_ckey = TRUE)
	visible_message(span_warning("As \the [src] opens, the pipes on \the [src] surge, before it grows dark."))
	log_and_message_admins("successfully opened \a [src] and became a [occupant_type].", M)

	var/list/uniform_options /*: list(path /obj/item/clothing/under) */
	var/list/shoe_options /*: list(path /obj/item/clothing/shoes) */
	var/list/head_options /*: list(path /obj/item/clothing/head) */
	var/list/headset_options /*: list(path /obj/item/radio/headset) */

	if(clothing_possibilities && clothing_possibilities.len)
		for(var/path in clothing_possibilities)
			if(ispath(path, /obj/item/clothing/under))
				if(!uniform_options)
					uniform_options = list()
				uniform_options |= path
			if(ispath(path, /obj/item/clothing/shoes))
				if(!shoe_options)
					shoe_options = list()
				shoe_options |= path
			if(ispath(path, /obj/item/clothing/head))
				if(!head_options)
					head_options = list()
				head_options |= path
			if(ispath(path, /obj/item/radio/headset))
				if(!headset_options)
					headset_options = list()
				headset_options |= path

	if(uniform_options && uniform_options.len)
		var/uniform_type = pick(uniform_options)
		var/obj/item/clothing/C = new uniform_type(H)
		H.equip_to_appropriate_slot(C)

	if(shoe_options && shoe_options.len)
		var/shoe_type = pick(shoe_options)
		var/obj/item/clothing/C = new shoe_type(H)
		H.equip_to_appropriate_slot(C)

	if(head_options && head_options.len)
		var/head_type = pick(head_options)
		var/obj/item/clothing/C = new head_type(H)
		H.equip_to_appropriate_slot(C)

	if(headset_options && headset_options.len)
		var/headset_type = pick(headset_options)
		var/obj/item/C = new headset_type(H)
		H.equip_to_appropriate_slot(C)

	if(spawn_with_emag)
		var/obj/item/card/emag/E = new(H)
		E.name = "broken card"
		E.set_description_antag("This is a 'disguised' emag, to make your escape from wherever you happen to be trapped.")
		H.equip_to_appropriate_slot(E)

	set_icon_state(icon_state_opened)

	H.forceMove(T)

	if(make_antag)
		var/datum/antagonist/antag = antag_all_antag_types()[make_antag]
		if(antag)
			if(antag.add_antagonist(H.mind, 1, 1, 0, 1, 1))
				log_admin("\The [src] made [key_name(src)] into a [antag.role_text].")

	if(start_injured) // Done 3 different times to disperse damage.
		H.injure(INJURY_BLUNT, rand(1,20), null, src)
		H.injure(INJURY_BLUNT, rand(1,20), null, src)
		H.injure(INJURY_BLUNT, rand(1,20), null, src)

	if(allow_appearance_change)
		H.change_appearance(APPEARANCE_ALL, H, check_species_whitelist = 1)
	H.offer_spawn_rename()


	spent(src, M)

// Manual Variant
// This one lacks the emag option due to the fact someone has to activate it, and they will probably help the person.
/obj/structure/ghost_pod/manual/human
	name = "mysterious cryopod"
	desc = "This is a pod which appears to contain a body."
	icon = 'icons/obj/Cryogenic2.dmi'
	icon_state = "sleeper_1"
	icon_state_opened = "sleeper_0"
	density = TRUE
	ghost_query_type = /datum/ghost_query/lost_passenger
	anchored = FALSE

	var/occupant_type = "lost passenger" as text

	var/allow_appearance_change = TRUE as num

	var/make_antag = MODE_STOWAWAY as text

	var/start_injured = TRUE as num

	var/list/clothing_possibilities //: list(path|list(path))

CAPABILITIES(/obj/structure/ghost_pod/manual/human)
	after_init(0, then(PROC_REF(init_clothing_setup)))

/obj/structure/ghost_pod/manual/human/proc/init_clothing_setup(datum/act/timer/A) as null
	handle_clothing_setup()


/obj/structure/ghost_pod/manual/human/proc/handle_clothing_setup() as null
	var/list/outfit_options /*: list(path) */ = list()

	outfit_options |= subtypesof(/obj/item/clothing/under/utility)
	outfit_options |= subtypesof(/obj/item/clothing/head/beret)
	outfit_options |= /obj/item/clothing/shoes/black
	outfit_options |= /obj/item/radio/headset
	clothing_possibilities = outfit_options

/obj/structure/ghost_pod/manual/human/create_occupant(mob/M)
	..()
	var/turf/T = get_turf(src)
	var/mob/living/carbon/human/H = new(src)

	H.injure(INJURY_CELLULAR, rand(1,5), null, src)
	if(M.mind)
		M.mind.transfer_to(H)
	to_chat(M, span_notice("You are a [occupant_type]!"))
	if(make_antag)
		to_chat(M, span_warning("Your intent may not be completely beneficial."))
	bind_player(H, M.ckey, as_ckey = TRUE)
	visible_message(span_warning("As \the [src] opens, the pipes on \the [src] surge, before it grows dark."))
	log_and_message_admins("successfully opened \a [src] and got a [occupant_type].", opening_actor)

	var/list/uniform_options /*: list(path /obj/item/clothing/under) */
	var/list/shoe_options /*: list(path /obj/item/clothing/shoes) */
	var/list/head_options /*: list(path /obj/item/clothing/head) */
	var/list/headset_options /*: list(path /obj/item/radio/headset) */

	if(clothing_possibilities && clothing_possibilities.len)
		for(var/path in clothing_possibilities)
			if(ispath(path, /obj/item/clothing/under))
				if(!uniform_options)
					uniform_options = list()
				uniform_options |= path
			if(ispath(path, /obj/item/clothing/shoes))
				if(!shoe_options)
					shoe_options = list()
				shoe_options |= path
			if(ispath(path, /obj/item/clothing/head))
				if(!head_options)
					head_options = list()
				head_options |= path
			if(ispath(path, /obj/item/radio/headset))
				if(!headset_options)
					headset_options = list()
				headset_options |= path

	if(uniform_options && uniform_options.len)
		var/uniform_type = pick(uniform_options)
		var/obj/item/clothing/C = new uniform_type(H)
		H.equip_to_appropriate_slot(C)

	if(shoe_options && shoe_options.len)
		var/shoe_type = pick(shoe_options)
		var/obj/item/clothing/C = new shoe_type(H)
		H.equip_to_appropriate_slot(C)

	if(head_options && head_options.len)
		var/head_type = pick(head_options)
		var/obj/item/clothing/C = new head_type(H)
		H.equip_to_appropriate_slot(C)

	if(headset_options && headset_options.len)
		var/headset_type = pick(headset_options)
		var/obj/item/C = new headset_type(H)
		H.equip_to_appropriate_slot(C)

	H.offer_spawn_rename()

	set_icon_state(icon_state_opened)

	H.forceMove(T)

	if(make_antag)
		var/datum/antagonist/antag = antag_all_antag_types()[make_antag]
		if(antag)
			if(antag.add_antagonist(H.mind, 1, 1, 0, 1, 1))
				log_admin("\The [src] made [key_name(src)] into a [antag.role_text].")

	if(start_injured) // Done 3 different times to disperse damage.
		H.injure(INJURY_BLUNT, rand(1,20), null, src)
		H.injure(INJURY_BLUNT, rand(1,20), null, src)
		H.injure(INJURY_BLUNT, rand(1,20), null, src)

	if(allow_appearance_change)
		H.change_appearance(APPEARANCE_ALL, H, check_species_whitelist = 1)

	visible_message(span_alien("\The [src] [pick("gurgles", "seizes", "clangs")] before releasing \the [H]!"))
