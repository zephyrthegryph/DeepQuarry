//Based on /manual/human but not created as a child for better control over how we create a mob.
/obj/structure/ghost_pod/manual/survivor
	name = "Emergency Cryopod"
	desc = "A damaged cryopod smeared with blood. An injured body seems frozen in time within."
	ghost_query_type = /datum/ghost_query/shipwreck_survivor
	var/occupant_type = "shipwreck survivor" as text

	icon = 'icons/obj/Cryogenic2.dmi'
	icon_state = "sleeper_1"
	icon_state_opened = "sleeper_0"
	density = TRUE

	var/allow_appearance_change = TRUE as num
	var/special_role = MODE_SURVIVOR as text //Set this to NULL as GM if you don't want the "survivor" stuff to fire.
	var/list/clothing_possibilities //: list(path|list(path))

	var/start_injured = FALSE as num //failsafe to prevent accidentally making a pod that deals damage when not intended

	var/suffer_brute = FALSE as num
	var/brute_severity = 20 as num //We inflict UP TO this much damage. Range is 1 to this value
	var/brute_instances = 3 as num //We inflict damage this many times. Helps spread it around multiple limbs!


	var/suffer_burn = FALSE as num
	var/burn_severity = 20 as num
	var/burn_instances = 3 as num

	var/suffer_toxloss = FALSE as num
	var/tox_severity = 20 as num

	var/suffer_oxloss = FALSE as num
	var/oxy_severity = 20 as num

	var/suffer_cloneloss = FALSE as num
	var/clone_severity = 5 as num

CAPABILITIES(/obj/structure/ghost_pod/manual/survivor)
	after_init(0, then(PROC_REF(init_clothing_setup)))

/obj/structure/ghost_pod/manual/survivor/proc/init_clothing_setup(datum/act/timer/A) as null
	handle_clothing_setup()


/obj/structure/ghost_pod/manual/survivor/trigger(mob/user)
	. = ..()
	desc += "\n The Pod's stasis is broken!"
	visible_message(message = span_warning("\The [src] hisses and blinks in a myriad of lights as its stasis ceases! \n \
	What or whoever lays beneath may yet stir once more, but their wounds may be too grevious... "),
	blind_message = span_warning("You hear hissing from [src]!"),
	runemessage = "HISS")


/obj/structure/ghost_pod/manual/survivor/proc/handle_clothing_setup() as null
	var/list/outfit_options /*: list(path) */ = list()

	outfit_options |= subtypesof(/obj/item/clothing/under/utility)
	outfit_options |= subtypesof(/obj/item/clothing/head/beret)
	outfit_options |= /obj/item/clothing/shoes/black
	outfit_options |= /obj/item/radio/headset
	clothing_possibilities = outfit_options

/obj/structure/ghost_pod/manual/survivor/create_occupant(mob/M)
	..()
	var/turf/T = get_turf(src)
	var/mob/living/carbon/human/H = new(src)
	if(M.mind)
		M.mind.transfer_to(H)
	to_chat(M, span_notice("You are a [occupant_type]!"))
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

	if(special_role)
		var/datum/antagonist/role = antag_all_antag_types()[special_role] //Explicitly NOT an antagonist.
		if(role)
			if(role.add_antagonist(H.mind, 1, 1, 0, 1, 1))
				log_admin("\The [src] made [key_name(src)] into a [role.role_text].")

	if(start_injured) //Doublechecking if we actually want them to be injured
		if(suffer_brute)
			for(var/br = 1, br < brute_instances, br++)
				H.injure(INJURY_BLUNT, rand(1,brute_severity), null, src)
		if(suffer_burn)
			for(var/bu = 1, bu < burn_instances, bu++)
				H.injure(INJURY_BURN, rand(1,burn_severity), null, src)
		if(suffer_oxloss)
			H.add_oxygen_debt(rand(1,oxy_severity), src) // spawned already suffocating
		if(suffer_toxloss)
			H.injure(INJURY_TOXIN, rand(1,tox_severity), null, src)
		if(suffer_cloneloss)
			H.injure(INJURY_CELLULAR, rand(1,clone_severity), null, src)

	if(allow_appearance_change)
		H.change_appearance(APPEARANCE_ALL, H, check_species_whitelist = 1)

	visible_message(span_alien("\The [src] [pick("gurgles", "seizes", "clangs")] before releasing \the [H]!"))
