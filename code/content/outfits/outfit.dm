GLOBAL_LIST_EMPTY(outfits_decls) //: list(/datum/decl/hierarchy/outfit)
GLOBAL_LIST_EMPTY(outfits_decls_by_type) //: list(path = /datum/decl/hierarchy/outfit)
GLOBAL_DATUM_INIT(outfits_decls_root, /datum/decl/hierarchy/outfit, new) // Rewuires the above lists

/proc/outfit_by_type(outfit_type /*: path */) as /datum/decl/hierarchy/outfit
	return GLOB.outfits_decls_by_type[outfit_type]

/datum/decl/hierarchy/outfit
	name = "Naked"

	var/uniform = null //: path|text|null
	var/suit = null //: path|text|null
	var/back = null //: path|null
	var/belt = null //: path|null
	var/gloves = null //: path|null
	var/shoes = null //: path|text|null
	var/head = null //: path|text|null
	var/mask = null //: path|null
	var/l_ear = null //: path|null
	var/r_ear = null //: path|null
	var/glasses = null //: path|null
	var/id = null //: num|text|null
	var/l_pocket = null //: path|text|null
	var/r_pocket = null //: path|null
	var/suit_store = null //: path|null
	var/r_hand = null //: path|null
	var/l_hand = null //: path|text|null
	// In the list(path=count,otherpath=count) format
	var/list/uniform_accessories /* webbing, armbands etc - fits in SLOT_ID_TIE */ //: list(path|text = num)
	var/list/backpack_contents //: list(path = num)

	var/id_type //: path|null
	var/id_desc as text|null
	var/id_slot as text|null

	var/pda_type //: path|null
	var/pda_slot as text|null

	var/id_pda_assignment as text|null

	var/headset = /obj/item/radio/headset //: path
	var/headset_alt = /obj/item/radio/headset/alt //: path
	var/headset_earbud = /obj/item/radio/headset/earbud //: path

	var/backpack = /obj/item/storage/backpack //: path
	var/satchel_one  = /obj/item/storage/backpack/satchel/norm //: path
	var/satchel_two  = /obj/item/storage/backpack/satchel //: path
	var/messenger_bag = /obj/item/storage/backpack/messenger //: path
	var/sports_bag = /obj/item/storage/backpack/sport //: path
	var/satchel_three = /obj/item/storage/backpack/satchel/strapless //: path

	var/flags as num|null // Specific flags

	var/undress = 1 as num	//Does the outfit undress the mob upon equp?

/datum/decl/hierarchy/outfit/New()
	..()

	if(is_hidden_category())
		return
	GLOB.outfits_decls_by_type[type] = src // ALLOW(registry): a type -> instance index of registered decl singletons (/datum/decl is a registry type: shared, immortal)
	dd_insertObjectList(GLOB.outfits_decls, src)

/datum/decl/hierarchy/outfit/proc/pre_equip(mob/living/carbon/human/H) as null
	switch(H.bio.headset)
		if(1) l_ear = headset
		if(2) l_ear = headset_alt
		if(3) l_ear = headset_earbud
	if(flags & OUTFIT_HAS_BACKPACK)
		switch(H.bio.backbag)
			if(2) back = backpack
			if(3) back = satchel_one
			if(4) back = satchel_two
			if(5) back = messenger_bag
			if(6) back = sports_bag
			if(7) back = satchel_three
			else back = null

/datum/decl/hierarchy/outfit/proc/post_equip(mob/living/carbon/human/H) as null
	if(flags & OUTFIT_HAS_JETPACK)
		var/obj/item/tank/jetpack/J = locate_within(H, /obj/item/tank/jetpack)
		if(!J)
			return
		J.jetpack_toggle_effect(H)
		J.toggle_valve()

/datum/decl/hierarchy/outfit/proc/equip(mob/living/carbon/human/H, rank as text, assignment as text) as num
	var/started = TICK_USAGE_REAL
	equip_base(H)
	return finish_equip(H, rank, assignment, TICK_DELTA_TO_MS(TICK_USAGE_REAL - started))

/datum/decl/hierarchy/outfit/proc/finish_equip(mob/living/carbon/human/H, rank as text, assignment as text, base_ms as num) as num
	var/started = TICK_USAGE_REAL

	rank = rank || id_pda_assignment
	assignment = id_pda_assignment || assignment || rank
	var/obj/item/card/id/W = equip_id(H, rank, assignment)
	if(W)
		rank = W.rank
		assignment = W.assignment
	var/id_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	started = TICK_USAGE_REAL
	equip_pda(H, rank, assignment)
	var/pda_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	started = TICK_USAGE_REAL

	wear_many(backpack_contents, H, SLOT_ID_IN_BACKPACK, "backpack_contents")
	var/pack_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	started = TICK_USAGE_REAL

	post_equip(H)

	if(W) // We set ID info last to ensure the ID photo is as correct as possible.
		H.set_id_info(W)
	log_world("JOIN_TIMING_OUTFIT: [name]: worn items [round(base_ms, 0.1)] ms, ID [round(id_ms, 0.1)] ms, PDA [round(pda_ms, 0.1)] ms, backpack contents [round(pack_ms, 0.1)] ms, post equip and ID info [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started), 0.1)] ms")
	return 1

/// One thing this outfit hands out: `ref` is a type or a VARIANT() reference (a collapsed family's old path), so it is made with variant_new(), never `new`.
/// A ref that makes nothing is skipped and logged, so one stale entry does not abort the rest of the join (a joiner once spawned with nothing).
/datum/decl/hierarchy/outfit/proc/make_item(ref /*: path|text */, mob/living/carbon/human/H, source as text) as /atom/movable
	var/atom/movable/made = variant_new(ref, H)
	if(!made)
		WARNING("outfit [type] ([name]) [source] names [ref ? "[ref]" : "null"], which makes nothing; skipped so the rest of the outfit still goes on")
	return made

/// Wears what this outfit puts in `slot`, if `ref` makes something.
/datum/decl/hierarchy/outfit/proc/wear_item(ref /*: path|text */, mob/living/carbon/human/H, slot as text, source as text, mob/new_player/lobby = null) as null
	var/started = TICK_USAGE_REAL
	var/obj/item/made = make_item(ref, H, source)
	var/made_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	if(made)
		var/wear_started = TICK_USAGE_REAL
		H.equip_to_slot_or_del(made, slot, lobby = lobby)
		var/wear_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - wear_started)
		if(H.client && made_ms + wear_ms >= 2)
			log_world("JOIN_TIMING_ITEM: [source] ([ref]): make [round(made_ms, 0.1)] ms, wear [round(wear_ms, 0.1)] ms")

/datum/decl/hierarchy/outfit/proc/wear_many(list/refs /*: list(path = num) */, mob/living/carbon/human/H, slot as text, source as text) as null
	for(var/ref in refs)
		var/number = LAZYACCESS(refs, ref)
		for(var/i=0,i<number,i++)
			wear_item(ref, H, slot, source)

/datum/decl/hierarchy/outfit/proc/equip_base(mob/living/carbon/human/H) as null
	var/list/rows /*: list(list(num|text)|list(path|text)) */ = base_wear_plan(H)
	for(var/i in 1 to length(rows))
		wear_next(H, rows, i)
	equip_base_tail(H)

/// Outfit declarations are shared. Freeze preference-dependent choices before another join can change them.
/datum/decl/hierarchy/outfit/proc/base_wear_plan(mob/living/carbon/human/H) as /list /*returns: list(list(num|text)|list(path|text))*/
	. = list()
	pre_equip(H)

	//Start with uniform,suit,backpack for additional slots
	if(uniform)
		. += list(list(uniform, SLOT_ID_UNIFORM, "uniform"))
	if(suit)
		// no_jacket pref deleted; always equip the default suit. Players who don't
		// want it pick an alternate uniform via the regular loadout system.
		. += list(list(suit, SLOT_ID_SUIT, "suit"))
	if(back)
		. += list(list(back, SLOT_ID_BACK, "back"))
	if(belt)
		. += list(list(belt, SLOT_ID_BELT, "belt"))
	if(gloves)
		. += list(list(gloves, SLOT_ID_GLOVES, "gloves"))
	if(shoes)
		. += list(list(shoes, SLOT_ID_SHOES, "shoes"))
	if(mask)
		. += list(list(mask, SLOT_ID_MASK, "mask"))
	if(head)
		. += list(list(head, SLOT_ID_HEAD, "head"))
	if(l_ear)
		. += list(list(l_ear, SLOT_ID_EAR_L, "l_ear"))
	if(r_ear)
		. += list(list(r_ear, SLOT_ID_EAR_R, "r_ear"))
	if(glasses)
		. += list(list(glasses, SLOT_ID_EYES, "glasses"))
	if(id)
		. += list(list(id, SLOT_ID_ID, "id"))
	if(l_pocket)
		. += list(list(l_pocket, SLOT_ID_POCKET_L, "l_pocket"))
	if(r_pocket)
		. += list(list(r_pocket, SLOT_ID_POCKET_R, "r_pocket"))
	if(suit_store)
		. += list(list(suit_store, SLOT_ID_SUIT_STORAGE, "suit_store"))

/// Only the lobby-owned body may be worn incrementally. Hands, survival gear and credentials wait for commit.
/datum/decl/hierarchy/outfit/proc/wear_next(mob/living/carbon/human/H, list/rows, index as num, mob/new_player/lobby = null) as null
	var/list/row = rows[index]
	wear_item(row[1], H, row[2], row[3], lobby)

/datum/decl/hierarchy/outfit/proc/equip_base_tail(mob/living/carbon/human/H) as null
	if(l_hand)
		var/obj/item/held_l = make_item(l_hand, H, "l_hand")
		if(held_l)
			H.put_in_l_hand(held_l)
	if(r_hand)
		var/obj/item/held_r = make_item(r_hand, H, "r_hand")
		if(held_r)
			H.put_in_r_hand(held_r)

	wear_many(uniform_accessories, H, SLOT_ID_TIE, "uniform_accessories")

	if(H.species)
		H.species.equip_survival_gear(H, flags&OUTFIT_EXTENDED_SURVIVAL, flags&OUTFIT_COMPREHENSIVE_SURVIVAL)

/// Central hook for assigning access to an ID card produced by this outfit.
/// Override this proc rather than rewriting equip_id() to change what access
/// a card receives.  The base implementation does nothing; job outfits and
/// special-role outfits provide their own overrides.
/// rank is the job title string passed into equip_id(), or null for free-form IDs.
/datum/decl/hierarchy/outfit/proc/assign_access(obj/item/card/id/C, rank as text) as null
	return

/datum/decl/hierarchy/outfit/proc/equip_id(mob/living/carbon/human/H, rank as text, assignment as text) as /obj/item/card/id
	if(!id_slot || !id_type)
		return
	var/obj/item/card/id/W = make_item(id_type, H, "id_type")
	if(!W)
		return
	if(id_desc)
		W.desc = id_desc
	if(rank)
		W.set_rank(rank)
	if(assignment)
		W.set_assignment(assignment)
	assign_access(W, rank)
	if(H.equip_to_slot_or_del(W, id_slot))
		return W

/datum/decl/hierarchy/outfit/proc/equip_pda(mob/living/carbon/human/H, rank as text, assignment as text) as /obj/item/pda
	if(!pda_slot || !pda_type)
		return
	var/obj/item/pda/pda = make_item(pda_type, H, "pda_type")
	if(!pda)
		return
	if(H.equip_to_slot_or_del(pda, pda_slot))
		pda.set_owner(H.real_name)
		pda.set_ownjob(assignment)
		pda.ownrank = rank
		pda.name = "PDA-[H.real_name] ([assignment])"
		return pda

/datum/decl/hierarchy/outfit/dd_SortValue()
	return name


/datum/decl/hierarchy/outfit/USDF/Marine
	name = "USDF marine"
	uniform = /obj/item/clothing/under/solgov/utility/army/urban
	shoes = /obj/item/clothing/shoes/boots/jackboots
	gloves = /obj/item/clothing/gloves/combat
	r_pocket = /obj/item/ammo_magazine/m95
	l_pocket = /obj/item/ammo_magazine/m95
	l_hand = /obj/item/ammo_magazine/m95
	r_hand = /obj/item/ammo_magazine/m95
	back = /obj/item/gun/projectile/automatic/battlerifle
	backpack_contents = list(/obj/item/storage/box = 1)
	hierarchy_type = /datum/decl/hierarchy/outfit/wizard
	head = /obj/item/clothing/head/helmet/combat/USDF
	suit = /obj/item/clothing/suit/armor/combat/USDF
	belt = /obj/item/storage/belt/security/tactical

	headset = /obj/item/radio/headset/centcom
	headset_alt = /obj/item/radio/headset/centcom
	headset_earbud = /obj/item/radio/headset/centcom

/datum/decl/hierarchy/outfit/USDF/Marine/equip_id(mob/living/carbon/human/H)
	var/obj/item/card/id/C = ..()
	C.name = "[H.real_name]'s military ID Card"
	C.set_icon_state("lifetime")
	C.set_access(SSaccess.get_all_station_access())
	C.add_access(SSaccess.get_all_centcom_access())
	C.set_assignment("USDF")
	C.set_registered_name(H.real_name)
	return C

/datum/decl/hierarchy/outfit/USDF/Officer
	name = "USDF officer"
	head = /obj/item/clothing/head/dress/army/command
	shoes = /obj/item/clothing/shoes/boots/jackboots
	uniform = /obj/item/clothing/under/solgov/mildress/army/command
	back = /obj/item/storage/backpack/satchel
	belt = /obj/item/gun/projectile/revolver/consul
	l_pocket = /obj/item/ammo_magazine/s44
	r_pocket = /obj/item/ammo_magazine/s44
	r_hand = /obj/item/clothing/accessory/holster/hip
	l_hand = VARIANT(/obj/item/clothing/accessory/tie/black)

	headset = /obj/item/radio/headset/centcom
	headset_alt = /obj/item/radio/headset/centcom
	headset_earbud = /obj/item/radio/headset/centcom

/datum/decl/hierarchy/outfit/USDF/Officer/equip_id(mob/living/carbon/human/H)
	var/obj/item/card/id/C = ..()
	C.name = "[H.real_name]'s military ID Card"
	C.set_icon_state("lifetime")
	C.set_access(SSaccess.get_all_station_access())
	C.add_access(SSaccess.get_all_centcom_access())
	C.set_assignment("USDF")
	C.set_registered_name(H.real_name)
	return C

/datum/decl/hierarchy/outfit/solcom/representative
	name = "SolGov Representative" // SolGov
	shoes = /obj/item/clothing/shoes/laceup
	uniform = /obj/item/clothing/under/suit_jacket/navy
	back = /obj/item/storage/backpack/satchel
	l_pocket = /obj/item/pen/blue
	r_pocket = /obj/item/pen/red
	r_hand = /obj/item/pda/centcom
	l_hand = /obj/item/clipboard

	headset = /obj/item/radio/headset/centcom
	headset_alt = /obj/item/radio/headset/centcom
	headset_earbud = /obj/item/radio/headset/centcom

/datum/decl/hierarchy/outfit/solcom/representative/equip_id(mob/living/carbon/human/H)
	var/obj/item/card/id/C = ..()
	C.name = "[H.real_name]'s SolGov ID Card" // SolGov
	C.set_icon_state("lifetime")
	C.set_access(SSaccess.get_all_station_access())
	C.add_access(SSaccess.get_all_centcom_access())
	C.set_assignment("SolGov Representative") // SolGov
	C.set_registered_name(H.real_name)
	return C

/datum/decl/hierarchy/outfit/imperial/soldier
	name = "Imperial soldier"
	head = /obj/item/clothing/head/helmet/combat/imperial
	shoes =/obj/item/clothing/shoes/leg_guard/combat/imperial
	gloves = /obj/item/clothing/gloves/arm_guard/combat/imperial
	uniform = VARIANT(/obj/item/clothing/under/imperial)
	mask = /obj/item/clothing/mask/gas/imperial
	suit = /obj/item/clothing/suit/armor/combat/imperial
	back = /obj/item/storage/backpack/satchel
	belt = /obj/item/storage/belt/security/tactical/bandolier
	l_pocket = /obj/item/cell/device/weapon
	r_pocket = /obj/item/cell/device/weapon
	r_hand = /obj/item/melee/energy/sword/imperial
	l_hand = /obj/item/shield/energy/imperial
	suit_store = /obj/item/gun/energy/imperial

	headset = /obj/item/radio/headset/syndicate
	headset_alt = /obj/item/radio/headset/syndicate
	headset_earbud = /obj/item/radio/headset/syndicate

/datum/decl/hierarchy/outfit/imperial/officer
	name = "Imperial officer"
	head = /obj/item/clothing/head/helmet/combat/imperial/centurion
	shoes = /obj/item/clothing/shoes/leg_guard/combat/imperial
	gloves = /obj/item/clothing/gloves/arm_guard/combat/imperial
	uniform = VARIANT(/obj/item/clothing/under/imperial)
	mask = /obj/item/clothing/mask/gas/imperial
	suit = /obj/item/clothing/suit/armor/combat/imperial/centurion
	belt = /obj/item/storage/belt/security/tactical/bandolier
	l_pocket = /obj/item/cell/device/weapon
	r_pocket = /obj/item/cell/device/weapon
	r_hand = /obj/item/melee/energy/sword/imperial
	l_hand = /obj/item/shield/energy/imperial
	suit_store = /obj/item/gun/energy/imperial

	headset = /obj/item/radio/headset/syndicate
	headset_alt = /obj/item/radio/headset/syndicate
	headset_earbud = /obj/item/radio/headset/syndicate

/*
SOUTHERN CROSS OUTFITS
Keep outfits simple. Spawn with basic uniforms and minimal gear. Gear instead goes in lockers. Keep this in mind if editing.
*/


/datum/decl/hierarchy/outfit/job/explorer2
	name = OUTFIT_JOB_NAME(JOB_EXPLORER)
	shoes = /obj/item/clothing/shoes/boots/winter/explorer
	uniform = /obj/item/clothing/under/explorer
	id_slot = SLOT_ID_ID
	pda_slot = SLOT_ID_POCKET_L
	pda_type = /obj/item/pda/explorer
	id_type = /obj/item/card/id/exploration
	id_pda_assignment = JOB_EXPLORER
	backpack = /obj/item/storage/backpack/explorer
	satchel_one = /obj/item/storage/backpack/satchel/explorer
	messenger_bag = /obj/item/storage/backpack/messenger/explorer
	flags = OUTFIT_HAS_BACKPACK|OUTFIT_COMPREHENSIVE_SURVIVAL

	headset = /obj/item/radio/headset/explorer
	headset_alt = /obj/item/radio/headset/alt/explorer
	headset_earbud = /obj/item/radio/headset/explorer

/datum/decl/hierarchy/outfit/job/pilot
	name = OUTFIT_JOB_NAME(JOB_PILOT)
	shoes = /obj/item/clothing/shoes/black
	uniform = /obj/item/clothing/under/rank/pilot1/no_webbing
	suit = /obj/item/clothing/suit/storage/toggle/bomber/pilot
	gloves = /obj/item/clothing/gloves/fingerless
	glasses = /obj/item/clothing/glasses/fakesunglasses/aviator
	uniform_accessories = list(/obj/item/clothing/accessory/storage/webbing/pilot1 = 1)
	id_slot = SLOT_ID_ID
	pda_slot = SLOT_ID_BELT
	pda_type = /obj/item/pda/pilot
	id_type = /obj/item/card/id/civilian/pilot
	id_pda_assignment = JOB_PILOT
	flags = OUTFIT_HAS_BACKPACK|OUTFIT_COMPREHENSIVE_SURVIVAL

	headset = /obj/item/radio/headset/pilot
	headset_alt = /obj/item/radio/headset/alt/pilot
	headset_earbud = /obj/item/radio/headset/alt/pilot

/datum/decl/hierarchy/outfit/job/medical/sar
	name = OUTFIT_JOB_NAME(JOB_FIELD_MEDIC)
	uniform = /obj/item/clothing/under/utility/blue
	shoes = /obj/item/clothing/shoes/boots/winter/explorer
	l_hand = /obj/item/storage/firstaid/regular
	belt = /obj/item/storage/belt/medical/emt
	pda_slot = SLOT_ID_POCKET_L
	pda_type = /obj/item/pda/sar
	id_type = /obj/item/card/id/exploration/fm
	id_pda_assignment = JOB_FIELD_MEDIC
	backpack = /obj/item/storage/backpack/explorer
	satchel_one = /obj/item/storage/backpack/satchel/explorer
	messenger_bag = /obj/item/storage/backpack/messenger/explorer
	flags = OUTFIT_HAS_BACKPACK|OUTFIT_EXTENDED_SURVIVAL|OUTFIT_COMPREHENSIVE_SURVIVAL

	headset = /obj/item/radio/headset/sar
	headset_alt = /obj/item/radio/headset/alt/sar
	headset_earbud = /obj/item/radio/headset/sar

/datum/decl/hierarchy/outfit/job/pathfinder
	name = OUTFIT_JOB_NAME(JOB_PATHFINDER)
	shoes = /obj/item/clothing/shoes/boots/winter/explorer
	uniform = /obj/item/clothing/under/explorer //TODO: Uniforms.
	id_slot = SLOT_ID_ID
	pda_slot = SLOT_ID_POCKET_L
	pda_type = /obj/item/pda/pathfinder
	id_type = /obj/item/card/id/exploration/head
	id_pda_assignment = JOB_PATHFINDER
	backpack = /obj/item/storage/backpack/explorer
	satchel_one = /obj/item/storage/backpack/satchel/explorer
	messenger_bag = /obj/item/storage/backpack/messenger/explorer
	flags = OUTFIT_HAS_BACKPACK|OUTFIT_EXTENDED_SURVIVAL|OUTFIT_COMPREHENSIVE_SURVIVAL

	headset = /obj/item/radio/headset/pathfinder
	headset_alt = /obj/item/radio/headset/alt/pathfinder
	headset_earbud = /obj/item/radio/headset/pathfinder

/datum/decl/hierarchy/outfit/job/assistant/explorer
	id_type = /obj/item/card/id/exploration
	flags = OUTFIT_HAS_BACKPACK|OUTFIT_COMPREHENSIVE_SURVIVAL
