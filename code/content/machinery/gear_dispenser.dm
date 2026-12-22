//////////////////////////////////////
// GEAR DISPENSER UNIT ///////////////
//////////////////////////////////////

#define GD_BUSY			1		// the dispenser is busy.
#define GD_ONEITEM		2		// only one type of suit comes out of this dispenser.
#define GD_NOGREED		4		// no-one is allowed more than one item from this TYPE of dispenser unless emagged
#define GD_UNLIMITED	8		// will not deplete amount when gear is taken
#define GD_UNIQUE		16		// each instance of this will allow people to take 1 thing

// Standard generic item list
/datum/gear_disp
	var/name = "gear" as text
	var/list/to_spawn //: list(path)
	var/amount = 0 as num
	var/list/req_one_access //: list(num)

/datum/gear_disp/proc/allowed(mob/living/carbon/human/user) as num
	if(LAZYLEN(req_one_access))
		var/accesses = user.GetAccess()
		return has_access(null, req_one_access, accesses)

	return 1

/datum/gear_disp/proc/spawn_gear(turf/T, mob/living/carbon/human/user) as /list /*returns: list(/obj/item)*/
	var/list/spawned = list()
	for(var/O in to_spawn)
		spawned += new O(T)
	return spawned

// For fluff/custom items
/datum/gear_disp/custom
	name = "custom"
	// Can do either/or of these
	var/ckey_allowed //: text|null
	var/character_allowed //: text|null

/datum/gear_disp/custom/allowed(mob/living/carbon/human/user)
	if(ckey_allowed && user.ckey != ckey_allowed)
		return 0

	if(character_allowed && user.real_name != character_allowed)
		return 0

	return ..()

/datum/gear_disp/trash
	name = "???"
	to_spawn = list(/obj/random/trash)
	amount = 50

// Voidsuits can have bits jammed onto them
/datum/gear_disp/voidsuit
	//var/list/to_spawn // Put other stuff that ISN'T one of the below
	var/voidsuit_type //: path|null
	var/voidhelmet_type //: path|null
	var/magboots_type //: path|null
	var/life_support = TRUE as num // try to spawn a tank or suit cooler
	var/refit = TRUE as num // should we adapt this to the user's species

/datum/gear_disp/voidsuit/spawn_gear(turf/T, mob/living/carbon/human/user)
	ASSERT(voidsuit_type)
	. = ..()
	if(voidsuit_type && !ispath(voidsuit_type, /obj/item/clothing/suit/space/void))
		log_world("## ERROR [src] can't spawn type [voidsuit_type] as a voidsuit")
		return
	if(voidhelmet_type && !ispath(voidhelmet_type, /obj/item/clothing/head/helmet/space/void))
		log_world("## ERROR [src] can't spawn type [voidsuit_type] as a voidhelmet")
		return
	if(magboots_type && !ispath(magboots_type, /obj/item/clothing/shoes/magboots))
		log_world("## ERROR [src] can't spawn type [magboots_type] as magboots")
		return

	var/obj/item/clothing/suit/space/void/voidsuit
	var/obj/item/clothing/head/helmet/space/void/voidhelmet
	var/obj/item/clothing/shoes/magboots/magboots

	var/list/spawned = list()

	voidsuit = new voidsuit_type(T)
	spawned += voidsuit // We only add the voidsuit so the game doesn't try to put the tank/helmet/boots etc into their hands

	// If we're supposed to make a helmet
	if(voidhelmet_type)
		// The coder may not have realized this type spawns its own helmet
		if(voidsuit.hood)
			log_world("## ERROR [src] created a voidsuit [voidsuit] and wants to add a helmet but it already has one")
		else
			voidhelmet = new voidhelmet_type()
			voidsuit.attach_helmet(voidhelmet)
	// If we're supposed to make boots
	if(magboots_type)
		// The coder may not have realized thist ype spawns its own boots
		if(voidsuit.boots)
			log_world("## ERROR [src] created a voidsuit [voidsuit] and wants to add a helmet but it already has one")
		else
			magboots = new magboots_type(voidsuit)
			rel_set(voidsuit, nameof(voidsuit.boots), magboots)

	if(refit)
		voidsuit.refit_for_species(user.species?.get_bodytype()) // does helmet and boots if they're attached

	if(life_support)
		if(HAS_SYNTHETIC_BIOLOGY(user))
			if(voidsuit.cooler)
				log_world("## ERROR [src] created a voidsuit [voidsuit] and wants to add a suit cooler but it already has one")
			else
				var/obj/item/life_support = new /obj/item/suit_cooling_unit(voidsuit)
				rel_set(voidsuit, nameof(voidsuit.cooler), life_support)
		else if(user.species?.breath_type)
			if(voidsuit.tank)
				log_world("## ERROR [src] created a voidsuit [voidsuit] and wants to add a tank but it already has one")
			else
				//Create a tank (if such a thing exists for this species)
				var/tanktext = "/obj/item/tank/" + "[user.species?.breath_type]"
				var/obj/item/tank/tankpath = text2type(tanktext)

				if(tankpath)
					var/obj/item/life_support = new tankpath(voidsuit)
					rel_set(voidsuit, nameof(voidsuit.tank), life_support)
				else
					voidsuit.audible_message("Dispenser warning: Unable to locate suitable airtank for user.")

	. += spawned

// For fluff/custom voidsuits
/datum/gear_disp/voidsuit/custom
	name = "custom voidsuit"
	// Can do either/or of these
	var/ckey_allowed //: text|null
	var/character_allowed //: text|null

/datum/gear_disp/voidsuit/custom/allowed(mob/living/carbon/human/user)
	if(ckey_allowed && user.ckey != ckey_allowed)
		return 0

	if(character_allowed && user.real_name != character_allowed)
		return 0

	return ..()

// The dispenser itself
/obj/machinery/gear_dispenser
	name = "gear dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch all kinds of equipment."
	icon = 'icons/obj/suitdispenser.dmi'
	icon_state = "geardispenser"
	anchored = TRUE
	density = TRUE
	var/list/dispenses //: list(path /datum/gear_disp)
	var/datum/gear_disp/one_setting
	/// The type one_setting starts as (owns_one(starts = nameof(one_setting_type))).
	var/one_setting_type = null //: path /datum/gear_disp|null
	var/dispenser_flags = GD_NOGREED|GD_UNLIMITED as num
	var/list/unique_dispense_list //: list(text)
	var/needs_power = 0 as num
	//req_one_access = list(whatever) // Note that each gear datum can have access, too.


CAPABILITIES(/obj/machinery/gear_dispenser)
	per_type(nameof(dispenses), PROC_REF(build_dispenses), copy_on_write = TRUE)
	setup(PROC_REF(make_gear_entries))
	setup(PROC_REF(register_distribution_bucket))
	op("vv_admin_add", topic_in(VV_TOPIC, "admin_add"), needs(req_rights(R_DEBUG|R_FUN)), asks(/datum/prompt/text, fields = list("title" = "Admin-load Dispenser", "question" = "Paste new gear pack JSON below. See example/code comments.", "default" = computed(PROC_REF(gear_pack_example)), "multiline" = TRUE, "timeout" = 0)), then(PROC_REF(vv_topic_admin_add)))
	op("gear_use", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), asks(/datum/prompt/choice/gear_dispenser, fields = list("title" = "Equipment Dispenser", "question" = "Select equipment to dispense.", "timeout" = 0), when_proc = PROC_REF(gear_has_selection)), then(PROC_REF(interaction_use)))
	owns_one(nameof(one_setting), /datum/gear_disp, starts = nameof(one_setting_type), starts_args = NO_LOC)
	emag(list(needs(req(PROC_REF(emag_refusal))), then(PROC_REF(on_emag))))

/// The custom dispenser is not emaggable (letting people emag this one would be bad times).
/obj/machinery/gear_dispenser/custom/emag_refusal(datum/act/op/A)
	return msg_reason("Your moral standards prevent you from emagging this machine!")

/// Why the dispenser can't be emagged, or null.
/obj/machinery/gear_dispenser/proc/emag_refusal(datum/act/op/A) as /datum/msg/instance
	return null

/obj/machinery/gear_dispenser/proc/make_gear_entries() as null
	var/list/real_gear_list /*: list(text = /datum/gear_disp) */ = list()
	for(var/gear in dispenses)
		var/datum/gear_disp/S = new gear
		real_gear_list[S.name] = S
	dispenses = real_gear_list



/obj/machinery/gear_dispenser/proc/interaction_use(datum/act/op/A) as num
	var/mob/living/carbon/human/user = A.actor
	if(dispenser_flags & GD_ONEITEM)
		if(can_use(user))
			set_dispenser_flags(dispenser_flags | GD_BUSY)
			dispense(one_setting, user)
	else if(A.answer)
		var/datum/prompt/choice/gear_dispenser/R = A.answer
		set_dispenser_flags(dispenser_flags | GD_BUSY)
		dispense(R.choices[R.value], user)
	return OP_OK

/// The dispenser is busy while the list is open; a cancel or a failed re-check frees it.
/obj/machinery/gear_dispenser/proc/dispense_cancelled() as null
	set_dispenser_flags(dispenser_flags & ~GD_BUSY)


/obj/machinery/gear_dispenser/proc/can_use(mob/living/carbon/human/user) as num
	var/list/used_by = GLOB.gear_distributed_to["[type]"]
	if(needs_power && !operable())
		to_chat(user,span_warning("The machine does not respond to your prodding."))
		return 0
	if(!istype(user))
		to_chat(user,span_warning("You can't use this!"))
		return 0
	if((dispenser_flags & GD_BUSY))
		to_chat(user,span_warning("Someone else is using this!"))
		return 0
	if((dispenser_flags & GD_ONEITEM) && !(dispenser_flags & GD_UNLIMITED) && !one_setting.amount)
		to_chat(user,span_warning("There's nothing in here!"))
		return 0
	if (!emagged())
		if ((dispenser_flags & GD_NOGREED) && (user.ckey in used_by))
			to_chat(user,span_warning("You've already picked up your gear!"))
			play_sfx(src, SFX_MACHINES_BUZZ_SIGH)
			return 0
		if ((dispenser_flags & GD_UNIQUE) && (user.ckey in unique_dispense_list))
			to_chat(user,span_warning("You've already picked up your gear!"))
			play_sfx(src, SFX_MACHINES_BUZZ_SIGH)
			return 0
	else
		audible_message("!'^&YouVE alreaDY pIC&$!Ked UP yOU%r Ge^!ar.")
		play_sfx(src, SFX_MACHINES_BUZZ_SIGH, 2)
		return 1
	// And finally
	if(allowed(user))
		return 1
	else
		to_chat(user,span_warning("Your access is rejected!"))
		play_sfx(src, SFX_MACHINES_BUZZ_SIGH, 2)
		return 0

/obj/machinery/gear_dispenser/proc/get_gear_list(mob/living/carbon/human/user) as /list /*returns: list(path = /datum/gear_disp)*/
	if(emagged())
		return dispenses

	var/list/choices /*: list(path = /datum/gear_disp) */ = list()
	for(var/choice in dispenses)
		var/datum/gear_disp/G = dispenses[choice]
		if(G.allowed(user))
			choices[choice] = G
	return choices

/obj/machinery/gear_dispenser/proc/dispense(datum/gear_disp/S,mob/living/carbon/human/user,greet=TRUE as num) as num
	if(!S.amount && !(dispenser_flags & GD_UNLIMITED))
		to_chat(user,span_warning("There are no more [S.name]s left!"))
		set_dispenser_flags(dispenser_flags & ~GD_BUSY)
		return 1
	else if(!(dispenser_flags & GD_UNLIMITED))
		S.amount--
	if((dispenser_flags & GD_NOGREED) && !emagged())
		GLOB.gear_distributed_to["[type]"] |= user.ckey
	if((dispenser_flags & GD_UNIQUE) && !emagged())
		LAZYOR(unique_dispense_list, user.ckey)

	animate_dispensing()
	after(src, dispense_anim_time, PROC_REF(dispense_finish), with = list(S, user, greet), keeps_dead = TRUE)

/// The dispensing animation is over: hand the gear out.
/obj/machinery/gear_dispenser/proc/dispense_finish(datum/gear_disp/S, mob/living/carbon/human/user, greet) as num
	set_dispenser_flags(dispenser_flags & ~GD_BUSY)
	var/turf/T = get_turf(src)
	if(!(S && T)) // in case we got destroyed while we slept
		return 1

	S.spawn_gear(T, user)

	if(emagged())
		set_emagged(FALSE)
	if(greet && user && !user.stat) // in case we got destroyed while we slept
		to_chat(user,span_notice("[S.name] dispensing processed. Have a good day."))

/// Deciseconds animate_dispensing() takes; dispense() hands the gear out after it.
/obj/machinery/gear_dispenser/var/dispense_anim_time = 45 as num

/obj/machinery/gear_dispenser/proc/animate_dispensing() as null
	flick("[icon_state]-scan",src)
	visible_message("\The [src] scans its user.", runemessage = "hums")
	after(src, 3 SECONDS, PROC_REF(animate_dispensing_flick))

/obj/machinery/gear_dispenser/proc/animate_dispensing_flick() as null
	flick("[icon_state]-dispense",src)
	set_dispenser_flags(dispenser_flags | GD_BUSY)

/obj/machinery/gear_dispenser/proc/on_emag(datum/act/op/A) as num
	set_emagged(TRUE)
	act_message(A.actor, src, others = span_warning("%U% slides a weird looking ID into %T%!"), \
		blind = span_warning("You temporarily short the safety mechanisms."))
	return OP_OK

// Just a different sprite
/obj/machinery/gear_dispenser/suit
	name = "suit dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch all kinds of space suits."
	icon_state = "suitdispenser2"

/obj/machinery/gear_dispenser/suit_old
	name = "suit dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch all kinds of space suits. An older model."
	icon_state = "suitdispenser"

/obj/machinery/gear_dispenser/suit_fancy
	name = "suit dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch all kinds of space suits. A newer model."
	icon_state = "suit_storage_map"
	var/obj/effect/overlay/vis/door
	var/datum/gear_disp/held_gear_disp
	var/special_frame as text|null
	/// The scanner is working while the gear is being dispensed (drawn as the "working" layer).
	var/dispense_working = FALSE as num

/obj/machinery/gear_dispenser/suit_fancy/proc/create_display_door() as null
	rel_set(src, nameof(door), add_vis_overlay("closed", layer = 4, unique = TRUE)) // the vis overlay service owns it


/obj/machinery/gear_dispenser/suit_fancy/draw(datum/look/look)
	..()
	look.state("suit_storage") // the map sprite is suit_storage_map

	if(special_frame)
		look.overlay(special_frame)

	look.overlay("working", when = dispense_working)

	if(needs_power && !operable())
		look.overlay("nopower")
	else
		look.overlay("light1")

	if(held_gear_disp())
		look.overlay("fullsuit")
		if(operable())
			look.overlay("light2")

CAPABILITIES(/obj/machinery/gear_dispenser/suit_fancy)
	setup(PROC_REF(create_display_door))
	op("take", hand(), priority(OP_PRIORITY_DEFAULT), ungated(), label("Take"), then(PROC_REF(interaction_take)))
	ref_one(nameof(door), /obj/effect/overlay/vis)
	ref_one(nameof(held_gear_disp), /datum/gear_disp)

/obj/machinery/gear_dispenser/suit_fancy/proc/interaction_take(datum/act/op/A) as num
	var/mob/living/carbon/human/user = A.actor
	if(held_gear_disp())
		var/turf/T = get_turf(user)
		var/list/spawned = held_gear_disp().spawn_gear(T, user)
		for(var/obj/item/I in spawned)
			user.put_in_hands(I)
		to_chat(user, span_notice("You remove the equipment from [src]."))
		rel_clear(src, nameof(held_gear_disp))
		animate_close()
		return TRUE
	return OP_DECLINE

/obj/machinery/gear_dispenser/suit_fancy/dispense(datum/gear_disp/S,mob/living/carbon/human/user,greet=TRUE as num)
	if(!S.amount && !(dispenser_flags & GD_UNLIMITED))
		to_chat(user,span_warning("There are no more [S.name]s left!"))
		set_dispenser_flags(dispenser_flags & ~GD_BUSY)
		return 1
	else if(!(dispenser_flags & GD_UNLIMITED))
		S.amount--
	if((dispenser_flags & GD_NOGREED) && !emagged())
		GLOB.gear_distributed_to["[type]"] |= user.ckey
	if((dispenser_flags & GD_UNIQUE) && !emagged())
		LAZYOR(unique_dispense_list, user.ckey)

	rel_set(src, nameof(held_gear_disp), S)

	animate_dispensing()
	after(src, dispense_anim_time, PROC_REF(dispense_finish), with = list(S, user, greet), keeps_dead = TRUE)

/obj/machinery/gear_dispenser/suit_fancy/dispense_finish(datum/gear_disp/S, mob/living/carbon/human/user, greet)
	set_dispenser_flags(dispenser_flags & ~GD_BUSY)

	if(emagged())
		set_emagged(FALSE)
	if(greet && S && user && !user.stat) // in case we got destroyed while we slept
		to_chat(user,span_notice("[S.name] dispensing processed. Have a good day."))

/obj/machinery/gear_dispenser/suit_fancy/dispense_anim_time = 60.5

/obj/machinery/gear_dispenser/suit_fancy/animate_dispensing()
	set_dispense_working(TRUE)
	after(src, 5 SECONDS, PROC_REF(animate_dispensing_flick))

/obj/machinery/gear_dispenser/suit_fancy/animate_dispensing_flick()
	door.icon_state = "open"
	flick("anim_open", door)
	after(src, 1.05 SECONDS, PROC_REF(animate_dispensing_lit))

/obj/machinery/gear_dispenser/suit_fancy/proc/animate_dispensing_lit() as null
	set_dispense_working(FALSE)

/obj/machinery/gear_dispenser/suit_fancy/proc/animate_close() as null
	door.icon_state = "closed"
	flick("anim_close", door)

// For fluff/custom items
/obj/machinery/gear_dispenser/custom
	name = "personal gear dispenser"

CAPABILITIES(/obj/machinery/gear_dispenser/custom)
	derives(nameof(dispenses), PROC_REF(custom_gear))

/// Every custom gear set there is (derives(), at init, before make_gear_entries() reads it).
/obj/machinery/gear_dispenser/custom/proc/custom_gear(target) as /list /*returns: list(path)*/
	return subtypesof(/datum/gear_disp/custom)

////////////////////////////// ERT SUIT DISPENSERS ///////////////////////////
// Non-sealed armor
/datum/gear_disp/ert/security_armor
	name = "Security (Armor)"
	to_spawn = list(/obj/item/clothing/suit/armor/vest/ert/security,/obj/item/clothing/head/helmet/ert/security)

/datum/gear_disp/ert/medical_armor
	name = "Medical (Armor)"
	to_spawn = list(/obj/item/clothing/suit/armor/vest/ert/medical,/obj/item/clothing/head/helmet/ert/medical)

/datum/gear_disp/ert/engineer_armor
	name = "Engineering (Armor)"
	to_spawn = list(/obj/item/clothing/suit/armor/vest/ert/engineer,/obj/item/clothing/head/helmet/ert/engineer)
// Voidsuit versions
/datum/gear_disp/voidsuit/ert/security_void
	name = "Security (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/responseteam/security
	refit = TRUE
	magboots_type = /obj/item/clothing/shoes/magboots/adv

/datum/gear_disp/voidsuit/ert/medical_void
	name = "Medical (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/responseteam/medical
	refit = TRUE
	magboots_type = /obj/item/clothing/shoes/magboots/adv

/datum/gear_disp/voidsuit/ert/engineer_void
	name = "Engineering (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/responseteam/engineer
	refit = TRUE
	magboots_type = /obj/item/clothing/shoes/magboots/adv
// Hardsuit versions
/datum/gear_disp/ert/security_rig
	name = "Security (Hardsuit)"
	to_spawn = list(/obj/item/rig/ert/security)

/datum/gear_disp/ert/medical_rig
	name = "Medical (Hardsuit)"
	to_spawn = list(/obj/item/rig/ert/medical)

/datum/gear_disp/ert/engineer_rig
	name = "Engineering (Hardsuit)"
	to_spawn = list(/obj/item/rig/ert/engineer)

/obj/machinery/gear_dispenser/suit/ert
	name = "ERT Suit Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch all kinds of space suits. This one distribributes Emergency Responder space suits."
	icon_state = "suitdispenserERT"
	dispenses = list(
		/datum/gear_disp/ert/security_armor,
		/datum/gear_disp/ert/medical_armor,
		/datum/gear_disp/ert/engineer_armor,
		/datum/gear_disp/voidsuit/ert/security_void,
		/datum/gear_disp/voidsuit/ert/medical_void,
		/datum/gear_disp/voidsuit/ert/engineer_void,
		/datum/gear_disp/ert/security_rig,
		/datum/gear_disp/ert/medical_rig,
		/datum/gear_disp/ert/engineer_rig,
	)
	req_one_access = list(ACCESS_CENT_SPECOPS)

////////////////////////////// STATION SUIT DISPENSERS ///////////////////////////
/datum/gear_disp/station/standard
	name = "Standard (Softsuit)"
	to_spawn = list(/obj/item/clothing/head/helmet/space, /obj/item/clothing/suit/space)

/datum/gear_disp/voidsuit/station/security
	name = "Security (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/security
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/security
	refit = TRUE
	req_one_access = list(ACCESS_BRIG)

/datum/gear_disp/voidsuit/station/engineering
	name = "Engineering (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/engineering
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/engineering
	refit = TRUE
	magboots_type = /obj/item/clothing/shoes/magboots
	req_one_access = list(ACCESS_ENGINE)

/datum/gear_disp/voidsuit/station/medical
	name = "Medical (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/medical
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/medical
	refit = TRUE
	req_one_access = list(ACCESS_MEDICAL)

/datum/gear_disp/voidsuit/station/atmos
	name = "Atmos Technician (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/atmos
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/atmos
	refit = TRUE
	req_one_access = list(ACCESS_ATMOSPHERICS)

/datum/gear_disp/voidsuit/station/paramedic
	name = JOB_PARAMEDIC + " (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/medical/emt
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/medical/emt
	refit = TRUE
	req_one_access = list(ACCESS_MEDICAL) // we don't have separate paramedic access

/datum/gear_disp/voidsuit/station/mining
	name = "Mining (Voidsuit)"
	voidsuit_type = /obj/item/clothing/suit/space/void/mining
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/mining
	refit = TRUE
	req_one_access = list(ACCESS_MINING)

/obj/machinery/gear_dispenser/suit/station
	name = "Station Suit Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch all kinds of space suits. This one is specialised towards station workers."
	dispenses = list(
		/datum/gear_disp/station/standard,
		/datum/gear_disp/voidsuit/station/security,
		/datum/gear_disp/voidsuit/station/engineering,
		/datum/gear_disp/voidsuit/station/medical,
		/datum/gear_disp/voidsuit/station/atmos,
		/datum/gear_disp/voidsuit/station/paramedic
	)

////////////////////////////// SOFT SUIT DISPENSERS ///////////////////////////
/obj/machinery/gear_dispenser/suit/standard
	name = "Soft Suit Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch a specific mass produced suit."
	dispenser_flags = GD_ONEITEM|GD_NOGREED|GD_UNLIMITED
	one_setting_type = /datum/gear_disp/station/standard

////////////////////////////// AUTOLOK SUIT DISPENSERS ///////////////////////////
/datum/gear_disp/voidsuit/autolok
	name = "AutoLok Voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/autolok
	refit = FALSE // it autofits

/obj/machinery/gear_dispenser/suit/autolok
	name = "AutoLok Suit Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch a specific AutoLok mass produced suit."
	icon_state = "suitdispenserAL"
	dispenser_flags = GD_ONEITEM|GD_NOGREED|GD_UNLIMITED
	one_setting_type = /datum/gear_disp/voidsuit/autolok

/obj/machinery/gear_dispenser/suit_fancy/autolok
	name = "AutoLok Suit Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch a specific AutoLok mass produced suit."
	dispenser_flags = GD_ONEITEM|GD_NOGREED|GD_UNLIMITED
	one_setting_type = /datum/gear_disp/voidsuit/autolok
	special_frame = "frame_grey"

////////////////////////////// MOEBIUS SUIT DISPENSERS ///////////////////////////
/datum/gear_disp/voidsuit/aether
	name = "Aether Voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/aether
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/aether

/obj/machinery/gear_dispenser/suit/aether
	name = "\improper Aether Voidsuit Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch a specific Aether-produced high-end suit."
	icon_state = "suitdispenserMB"
	dispenser_flags = GD_ONEITEM|GD_NOGREED|GD_UNLIMITED
	one_setting_type = /datum/gear_disp/voidsuit/aether

/obj/machinery/gear_dispenser/suit_fancy/aether
	name = "\improper Aether Voidsuit Dispenser"
	desc = "A commercial U-Tak-It Dispenser unit designed to fetch a specific Aether-produced high-end suit."
	dispenser_flags = GD_ONEITEM|GD_NOGREED|GD_UNLIMITED
	one_setting_type = /datum/gear_disp/voidsuit/aether
	special_frame = "frame_purple"

////////////////////////////// COMMONWEALTH SUIT DISPENSERS ///////////////////////////
/datum/gear_disp/voidsuit/com_mining
	name = "Commonwealth mining voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/mining/alt2
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/mining/alt2

/datum/gear_disp/voidsuit/com_riot
	name = "Commonwealth crowd control voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/security/riot/alt
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/security/riot/alt

/datum/gear_disp/voidsuit/com_pilot
	name = "Commonwealth pilot voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/pilot/alt2
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/pilot/alt2

/datum/gear_disp/voidsuit/com_medical
	name = "Commonwealth medical voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/medical/alt2
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/medical/alt2

/datum/gear_disp/voidsuit/com_explorer
	name = "Commonwealth explorer voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/exploration/alt2
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/exploration/alt2

/datum/gear_disp/voidsuit/com_engineering
	name = "Commonwealth engineering voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/engineering/alt2
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/engineering/alt2

/datum/gear_disp/voidsuit/com_atmos
	name = "Commonwealth atmos voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/atmos/alt2
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/atmos/alt2

/datum/gear_disp/voidsuit/com_command
	name = "Commonwealth command voidsuit"
	voidsuit_type = /obj/item/clothing/suit/space/void/captain/alt
	voidhelmet_type = /obj/item/clothing/head/helmet/space/void/captain/alt

/obj/machinery/gear_dispenser/suit/commonwealth
	name = "\improper Commonwealth Voidsuit Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch surplus Commonwealth voidsuits."
	icon_state = "suitdispenserMB"
	dispenser_flags = GD_NOGREED|GD_UNLIMITED
	dispenses = list(
		/datum/gear_disp/voidsuit/com_mining,
		/datum/gear_disp/voidsuit/com_riot,
		/datum/gear_disp/voidsuit/com_pilot,
		/datum/gear_disp/voidsuit/com_medical,
		/datum/gear_disp/voidsuit/com_explorer,
		/datum/gear_disp/voidsuit/com_engineering,
		/datum/gear_disp/voidsuit/com_atmos,
		/datum/gear_disp/voidsuit/com_command
	)

/obj/machinery/gear_dispenser/suit_fancy/commonwealth
	name = "\improper Commonwealth Voidsuit Dispenser"
	desc = "A commercial U-Tak-It Dispenser unit designed to fetch surplus Commonwealth voidsuits."
	dispenser_flags = GD_NOGREED|GD_UNLIMITED
	one_setting_type = /datum/gear_disp/voidsuit/aether
	special_frame = "frame_red"
	dispenses = list(
		/datum/gear_disp/voidsuit/com_mining,
		/datum/gear_disp/voidsuit/com_riot,
		/datum/gear_disp/voidsuit/com_pilot,
		/datum/gear_disp/voidsuit/com_medical,
		/datum/gear_disp/voidsuit/com_explorer,
		/datum/gear_disp/voidsuit/com_engineering,
		/datum/gear_disp/voidsuit/com_atmos,
		/datum/gear_disp/voidsuit/com_command
	)

// Adminbuse
/obj/machinery/gear_dispenser/vv_get_dropdown()
	. = ..()
	VV_DROPDOWN_OPTION("", "---")
	VV_DROPDOWN_OPTION("admin_add", "Add New Gear")


/obj/machinery/gear_dispenser/proc/vv_topic_admin_add(datum/act/op/A) as num
	gear_pack_load(A.actor, A.answer?.value)
	A.actor.client?.debug_variables(src)
	return OP_OK

/obj/machinery/gear_dispenser/proc/gear_pack_load(mob/user, input) as null
	if(isnull(input))
		return

	var/list/parsed /*: json */ = json_decode(input)

	if(!islist(parsed))
		return

	var/list/running = list()
	for(var/entry in parsed)
		if(!islist(entry))
			continue
		var/list/this_entry = entry
		var/option_name = text_or_null(this_entry["menuoption"])
		var/list/types = this_entry["gearlist"]
		var/list/access = this_entry["req_one_access"]

		if(!option_name || !islist(types))
			continue

		for(var/t in types)
			if(ispath(t))
				continue
			types -= t
			var/tnew = text2type(t)
			if(ispath(tnew))
				types += tnew

		var/datum/gear_disp/G = new()

		G.name = option_name
		G.to_spawn = types

		if(LAZYLEN(access))
			G.req_one_access = access

		running[option_name] = G
	to_chat(user, "[src] added [running.len] entries")
	set_dispenses(running)

////////////////////////////// RANDOM SUIT AND WEAPON DISPENSERS ///////////////////////////

/obj/machinery/gear_dispenser/randomvoidsuit
	name = "Suit Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch voidsuits."
	icon_state = "suitdispenserAL"
	dispenser_flags = GD_ONEITEM|GD_NOGREED
	one_setting_type = /datum/gear_disp/voidsuit/random

/datum/gear_disp/voidsuit/random
	name = "Voidsuit"
	to_spawn = list()
	amount = 4

/datum/gear_disp/voidsuit/random/spawn_gear(turf/T, mob/living/carbon/user)
	// I copied these from the /obj/random/multiple/voidsuit, but added the "suit" and "helmet"
	var/list/choice = pick(
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void,
			"helmet" = /obj/item/clothing/head/helmet/space/void
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/atmos,
			"helmet" = /obj/item/clothing/head/helmet/space/void/atmos
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/atmos/alt,
			"helmet" = /obj/item/clothing/head/helmet/space/void/atmos/alt
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/engineering,
			"helmet" = /obj/item/clothing/head/helmet/space/void/engineering
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/engineering/alt,
			"helmet" = /obj/item/clothing/head/helmet/space/void/engineering/alt
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/engineering/hazmat,
			"helmet" = /obj/item/clothing/head/helmet/space/void/engineering/hazmat
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/engineering/construction,
			"helmet" = /obj/item/clothing/head/helmet/space/void/engineering/construction
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/engineering/salvage,
			"helmet" = /obj/item/clothing/head/helmet/space/void/engineering/salvage
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/medical,
			"helmet" = /obj/item/clothing/head/helmet/space/void/medical
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/medical/veymed,
			"helmet" = /obj/item/clothing/head/helmet/space/void/medical/veymed
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/medical/bio,
			"helmet" = /obj/item/clothing/head/helmet/space/void/medical/bio
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/medical/emt,
			"helmet" = /obj/item/clothing/head/helmet/space/void/medical/emt
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/merc,
			"helmet" = /obj/item/clothing/head/helmet/space/void/merc
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/merc/fire,
			"helmet" = /obj/item/clothing/head/helmet/space/void/merc/fire
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/mining,
			"helmet" = /obj/item/clothing/head/helmet/space/void/mining
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/mining/alt,
			"helmet" = /obj/item/clothing/head/helmet/space/void/mining/alt
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/security,
			"helmet" = /obj/item/clothing/head/helmet/space/void/security
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/security/alt,
			"helmet" = /obj/item/clothing/head/helmet/space/void/security/alt
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/security/riot,
			"helmet" = /obj/item/clothing/head/helmet/space/void/security/riot
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/exploration,
			"helmet" = /obj/item/clothing/head/helmet/space/void/exploration
		),
		prob(5);list(
			"suit" = /obj/item/clothing/suit/space/void/pilot,
			"helmet" = /obj/item/clothing/head/helmet/space/void/pilot
		))
	voidsuit_type = choice["suit"]
	voidhelmet_type = choice["helmet"]
	return ..()

/obj/machinery/gear_dispenser/randomweapons
	name = "Weapon Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch weapons."
	dispenser_flags = GD_ONEITEM|GD_NOGREED
	one_setting_type = /datum/gear_disp/randomweapons

/datum/gear_disp/randomweapons
	name = "Weapon"
	amount = 2

/datum/gear_disp/randomweapons/spawn_gear(turf/T, mob/living/carbon/user)
	var/choice = pick(
					prob(3);/obj/random/multiple/gun/projectile/handgun,
					prob(2);/obj/random/multiple/gun/projectile/smg,
					prob(2);/obj/random/multiple/gun/projectile/shotgun,
					prob(1);/obj/random/multiple/gun/projectile/rifle)
	to_spawn = list(choice)
	return ..()

///////////////////Adventure Box//////////////////////////

/obj/machinery/gear_dispenser/adventure_box
	name = "Dispenser"
	desc = "An industrial U-Tak-It Dispenser unit designed to fetch items that one might need in dangerous scenarios!"
	dispenser_flags = GD_UNIQUE
	dispenses = list(
		/datum/gear_disp/adventure_box/awayloot,
		/datum/gear_disp/adventure_box/food,
		/datum/gear_disp/adventure_box/medical,
		/datum/gear_disp/adventure_box/tools,
		/datum/gear_disp/adventure_box/armor,
		/datum/gear_disp/adventure_box/light
		)
	var/chance_to_delete = 0 as num

CAPABILITIES(/obj/machinery/gear_dispenser/adventure_box)
	rolls(nameof(discarded), PROC_REF(roll_discarded))
	after_init(0, then(PROC_REF(discard_rolled)))

/// Rolled at creation: this box is not placed after all (chance_to_delete percent).
/obj/machinery/gear_dispenser/adventure_box/var/discarded = FALSE as num

/// Rolled before init (rolls()): whether this box is one of those removed.
/obj/machinery/gear_dispenser/adventure_box/proc/roll_discarded(datum/roller/R) as num
	return R.chance(chance_to_delete)

/obj/machinery/gear_dispenser/adventure_box/proc/discard_rolled(datum/act/A) as null
	if(discarded)
		spent(src)

/datum/gear_disp/adventure_box/medical
	name = "Medkit"
	to_spawn = list(/obj/random/firstaid)
	amount = 2

/datum/gear_disp/adventure_box/awayloot
	name = "Curious Item"
	to_spawn = list(/obj/random/awayloot/nofail)
	amount = 5

/datum/gear_disp/adventure_box/food
	name = "Food Plate"
	to_spawn = list(
					/obj/item/reagent_containers/food/snacks/candy/proteinbar,
					/obj/item/reagent_containers/food/snacks/no_raisin,
					/obj/item/reagent_containers/food/drinks/tea
					)
	amount = 10

/datum/gear_disp/adventure_box/tools
	name = "Tools"
	to_spawn = list(
					/obj/random/tool,
					/obj/random/tool,
					/obj/random/tool,
					/obj/item/storage/belt/utility
					)
	amount = 5

/datum/gear_disp/adventure_box/armor
	name = "Armor"
	to_spawn = list(
					/obj/item/clothing/suit/armor/vest,
					/obj/item/clothing/head/helmet/bulletproof,
					/obj/item/clothing/shoes/boots/jackboots
					)
	amount = 1

/datum/gear_disp/adventure_box/light
	name = "Flashlight"
	to_spawn = list(/obj/item/flashlight/maglight)
	amount = 2

/datum/gear_disp/adventure_box/weapon
	name = "Ranged Weapon"
	amount = 1
//from /obj/random/projectile/random
/datum/gear_disp/adventure_box/weapon/spawn_gear(turf/T, mob/living/carbon/user)
	var/choice = pick(
					prob(3);/obj/random/multiple/gun/projectile/handgun,
					prob(2);/obj/random/multiple/gun/projectile/smg,
					prob(2);/obj/random/multiple/gun/projectile/shotgun,
					prob(1);/obj/random/multiple/gun/projectile/rifle)
	to_spawn = list(choice)
	return ..()

/obj/machinery/gear_dispenser/adventure_box/weapon
	dispenses = list(
		/datum/gear_disp/adventure_box/awayloot,
		/datum/gear_disp/adventure_box/food,
		/datum/gear_disp/adventure_box/medical,
		/datum/gear_disp/adventure_box/tools,
		/datum/gear_disp/adventure_box/armor,
		/datum/gear_disp/adventure_box/light,
		/datum/gear_disp/adventure_box/weapon
		)

/obj/machinery/gear_dispenser/proc/gear_has_selection(datum/act/op/A) as num
	return !(dispenser_flags & GD_ONEITEM)

/// The prompt owns the dispenser's temporary busy state; every end path dismisses it.
/datum/prompt/choice/gear_dispenser
	var/selection_ready = FALSE as num
	var/obj/machinery/gear_dispenser/dispenser
	recheck_on_open = TRUE

CAPABILITIES(/datum/prompt/choice/gear_dispenser)
	ref_one(nameof(dispenser), /obj/machinery/gear_dispenser)

/datum/prompt/choice/gear_dispenser/prepare(datum/act/A)
	..()
	var/obj/machinery/gear_dispenser/D = A?.holder
	if(!istype(D) || !D.can_use(answerer))
		return
	rel_set(src, nameof(dispenser), D)
	choices = D.get_gear_list(answerer)
	if(!length(choices))
		to_chat(answerer, span_warning("\The [D] doesn't have anything to dispense for you!"))
		return
	D.set_dispenser_flags(D.dispenser_flags | GD_BUSY)
	selection_ready = TRUE

/datum/prompt/choice/gear_dispenser/recheck_extra()
	if(!selection_ready)
		return "no equipment selection is available"
	return null

/datum/prompt/choice/gear_dispenser/dismiss()
	var/obj/machinery/gear_dispenser/D = dispenser
	if(selection_ready && istype(D))
		D.dispense_cancelled()
	..()

#undef GD_BUSY
#undef GD_ONEITEM
#undef GD_UNLIMITED
#undef GD_UNIQUE


/// held gear disp (a relation view: it reads null once the target is deleted).
/obj/machinery/gear_dispenser/suit_fancy/proc/held_gear_disp() as /datum/gear_disp
	return held_gear_disp

/obj/machinery/gear_dispenser/proc/gear_pack_example(datum/act/op/A) as text
	return @{"[
	{
		"menuoption": "Cool suit one",
		"gearlist": ["/obj/item/clothing/suit/space", "/obj/item/clothing/head/helmet/space"],
		"req_one_access": [5,63]
	},
	{
		"menuoption": "Selection two",
		"gearlist": ["/obj/random/trash"]
	}
]"}

/obj/machinery/gear_dispenser/proc/register_distribution_bucket() as null
	if(!GLOB.gear_distributed_to["[type]"] && (dispenser_flags & GD_NOGREED))
		GLOB.gear_distributed_to["[type]"] = list()

#undef GD_NOGREED

/obj/machinery/gear_dispenser/proc/build_dispenses() as /list /*returns: list(path /datum/gear_disp/trash)*/
	return list(/datum/gear_disp/trash)
