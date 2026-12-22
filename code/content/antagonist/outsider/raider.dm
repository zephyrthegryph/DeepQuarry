
/datum/antagonist/raider
	id = MODE_RAIDER
	role_type = BE_RAIDER
	role_text = "Raider"
	role_text_plural = "Raiders"
	bantype = "raider"
	antag_indicator = "mutineer"
	landmark_id = "voxstart"
	welcome_text = "Use :H to talk on your encrypted channel."
	flags = ANTAG_OVERRIDE_JOB | ANTAG_CLEAR_EQUIPMENT | ANTAG_CHOOSE_NAME | ANTAG_VOTABLE | ANTAG_SET_APPEARANCE | ANTAG_HAS_LEADER
	antaghud_indicator = "hudmutineer"

	hard_cap = 4
	hard_cap_round = 8
	initial_spawn_req = 3
	initial_spawn_target = 3

	id_type = /obj/item/card/id/syndicate

	// Heist overrides check_victory() and doesn't need victory or loss strings/tags.
	var/static/list/raider_uniforms = list( //: list(path|text)
		VARIANT(/obj/item/clothing/under/soviet),
		/obj/item/clothing/under/pirate,
		VARIANT(/obj/item/clothing/under/redcoat),
		VARIANT(/obj/item/clothing/under/serviceoveralls),
		VARIANT(/obj/item/clothing/under/captain_fly),
		/obj/item/clothing/under/det,
		/obj/item/clothing/under/color/brown,
		)

	var/static/list/raider_shoes = list( //: list(path|text)
		/obj/item/clothing/shoes/boots/jackboots,
		/obj/item/clothing/shoes/boots/workboots,
		VARIANT(/obj/item/clothing/shoes/brown),
		/obj/item/clothing/shoes/laceup
		)

	var/static/list/raider_glasses = list( //: list(path)
		/obj/item/clothing/glasses/thermal,
		/obj/item/clothing/glasses/thermal/plain/eyepatch,
		/obj/item/clothing/glasses/thermal/plain/monocle
		)

	var/static/list/raider_helmets = list( //: list(path)
		/obj/item/clothing/head/bearpelt,
		/obj/item/clothing/head/ushanka,
		/obj/item/clothing/head/pirate,
		/obj/item/clothing/head/bandana,
		/obj/item/clothing/head/hgpiratecap,
		)

	var/static/list/raider_suits = list( //: list(path|text)
		/obj/item/clothing/suit/pirate,
		/obj/item/clothing/suit/hgpirate,
		/obj/item/clothing/suit/storage/toggle/bomber,
		/obj/item/clothing/suit/storage/toggle/leather_jacket,
		/obj/item/clothing/suit/storage/toggle/brown_jacket,
		/obj/item/clothing/suit/storage/toggle/hoodie,
		VARIANT(/obj/item/clothing/suit/storage/toggle/hoodie/black),
		/obj/item/clothing/suit/unathi/mantle,
		/obj/item/clothing/accessory/poncho,
		)

	var/static/list/raider_guns = list( //: list(list(path)|path)
		/obj/item/gun/energy/laser,
		/obj/item/gun/energy/retro,
		/obj/item/gun/energy/xray,
		/obj/item/gun/energy/mindflayer,
		/obj/item/gun/energy/toxgun,
		/obj/item/gun/energy/stunrevolver,
		/obj/item/gun/energy/stunrevolver/vintage,
		/obj/item/gun/energy/ionrifle,
		/obj/item/gun/energy/taser,
		/obj/item/gun/energy/crossbow/largecrossbow,
		/obj/item/gun/launcher/crossbow,
		/obj/item/gun/launcher/grenade,
		/obj/item/gun/launcher/pneumatic,
		/obj/item/gun/projectile/automatic/mini_uzi,
		/obj/item/gun/projectile/automatic/c20r,
		/obj/item/gun/projectile/automatic/wt550,
		/obj/item/gun/projectile/automatic/sts35,
		/obj/item/gun/projectile/automatic/bullpup,
		/obj/item/gun/projectile/automatic/tommygun,
		/obj/item/gun/projectile/silenced,
		/obj/item/gun/projectile/shotgun/pump,
		/obj/item/gun/projectile/shotgun/pump/combat,
		/obj/item/gun/projectile/shotgun/pump/rifle,
		/obj/item/gun/projectile/shotgun/doublebarrel,
		/obj/item/gun/projectile/shotgun/doublebarrel/pellet,
		/obj/item/gun/projectile/shotgun/doublebarrel/sawn,
		/obj/item/gun/projectile/colt/detective,
		/obj/item/gun/projectile/pistol,
		/obj/item/gun/projectile/p92x,
		/obj/item/gun/projectile/revolver,
		/obj/item/gun/projectile/pirate,
		/obj/item/gun/projectile/revolver/judge,
		list(/obj/item/gun/projectile/luger,/obj/item/gun/projectile/luger/brown),
		list(/obj/item/gun/projectile/deagle, /obj/item/gun/projectile/deagle/gold, /obj/item/gun/projectile/deagle/camo)
		)

	var/static/list/raider_holster = list( //: list(path)
		/obj/item/clothing/accessory/holster/armpit,
		/obj/item/clothing/accessory/holster/waist,
		/obj/item/clothing/accessory/holster/hip
		)

/datum/antagonist/raider/New()
	..()

/datum/antagonist/raider/update_access(mob/living/player)
	for(var/obj/item/storage/wallet/W in contents_of(player))
		for(var/obj/item/card/id/id in contents_of(W))
			id.name = "[player.real_name]'s Passport"
			id.set_registered_name(player.real_name)
			W.name = "[initial(W.name)] ([id.name])"

/datum/antagonist/raider/create_global_objectives()

	if(!..())
		return 0

	var/i = 1
	var/max_objectives = pick(2,2,2,2,3,3,3,4)
	rel_clear(src, nameof(global_objectives))
	while(i<= max_objectives)
		var/list/goals /*: list(text) */ = list("kidnap","loot","salvage")
		var/goal = pick(goals)
		var/datum/objective/heist/O

		if(goal == "kidnap")
			goals -= "kidnap"
			O = new /datum/objective/heist/kidnap()
		else if(goal == "loot")
			O = new /datum/objective/heist/loot()
		else
			O = new /datum/objective/heist/salvage()
		O.choose_target()
		rel_add(src, nameof(global_objectives), O)

		i++

	rel_add(src, nameof(global_objectives), new /datum/objective/heist/preserve_crew)
	return 1

/datum/antagonist/raider/check_victory()
	// Totally overrides the base proc.
	var/win_type = "Major"
	var/win_group = "Crew"
	var/win_msg = ""

	//No objectives, go straight to the feedback.
	if(CONFIG_GET(flag/objectives_disabled) || !length(global_objectives))
		return

	var/success = length(global_objectives)
	//Decrease success for failed objectives.
	for(var/datum/objective/O in global_objectives)
		if(!(O.check_completion())) success--
	//Set result by objectives.
	if(success == length(global_objectives))
		win_type = "Major"
		win_group = "Raider"
	else if(success > 2)
		win_type = "Minor"
		win_group = "Raider"
	else
		win_type = "Minor"
		win_group = "Crew"
	//Now we modify that result by the state of the crew.
	if(antags_are_dead())
		win_type = "Major"
		win_group = "Crew"
		win_msg += span_bold("The Raiders have been wiped out!")
	else if(is_raider_crew_safe())
		if(win_group == "Crew" && win_type == "Minor")
			win_type = "Major"
		win_group = "Crew"
		win_msg += span_bold("The Raiders have left someone behind!")
	else
		if(win_group == "Raider")
			if(win_type == "Minor")
				win_type = "Major"
			win_msg += span_bold("The Raiders escaped the station!")
		else
			win_msg += span_bold("The Raiders were repelled!")

	to_chat(world, span_boldannounce(span_large("[win_type] [win_group] victory!")))
	to_chat(world, span_filter_system("[win_msg]"))
	feedback_set_details("round_end_result","heist - [win_type] [win_group]")

/datum/antagonist/raider/proc/is_raider_crew_safe() as num

	if(!current_antagonists || length(current_antagonists) == 0)
		return 0

	for(var/datum/mind/player in current_antagonists)
		if(!player.current || get_area(player.current) != locate(/area/shuttle/skipjack)) // Changed locate to work with new condensed shuttles
			return 0
	return 1

/datum/antagonist/raider/equip(mob/living/carbon/human/player)

	if(!..())
		return 0

	if(player.species && player.species.get_bodytype() == SPECIES_VOX)
		equip_vox(player)
	else
		var/new_shoes =   pick(raider_shoes)
		var/new_uniform = pick(raider_uniforms)
		var/new_glasses = pick(raider_glasses)
		var/new_helmet =  pick(raider_helmets)
		var/new_suit =    pick(raider_suits)

		player.equip_to_slot_or_del(new new_shoes(player),SLOT_ID_SHOES)
		if(!player.get_equipped_item(SLOT_ID_SHOES))
			//If equipping shoes failed, fall back to equipping sandals
			var/fallback_type = pick(/obj/item/clothing/shoes/sandal, /obj/item/clothing/shoes/boots/jackboots/toeless)
			player.equip_to_slot_or_del(new fallback_type(player), SLOT_ID_SHOES)

		player.equip_to_slot_or_del(new new_uniform(player),SLOT_ID_UNIFORM)
		player.equip_to_slot_or_del(new new_glasses(player),SLOT_ID_EYES)
		player.equip_to_slot_or_del(new new_helmet(player),SLOT_ID_HEAD)
		player.equip_to_slot_or_del(new new_suit(player),SLOT_ID_SUIT)
		equip_weapons(player)

	var/obj/item/card/id/id = create_id(JOB_ALT_VISITOR, player, equip = 0)
	id.name = "[player.real_name]'s Passport"
	id.set_assignment(JOB_ALT_VISITOR)
	var/obj/item/storage/wallet/W = new(player)
	W.insert_item(id)
	player.equip_to_slot_or_del(W, SLOT_ID_ID)
	spawn_money(rand(50,150)*10,W)
	create_radio(RAID_FREQ, player)

	return 1

/datum/antagonist/raider/proc/equip_weapons(mob/living/carbon/human/player) as null
	var/new_gun = pick(raider_guns)
	var/new_holster = pick(raider_holster) //raiders don't start with any backpacks, so let's be nice and give them a holster if they can use it.
	var/turf/T = get_turf(player)

	var/obj/item/primary = new new_gun(T)
	var/obj/item/clothing/accessory/holster/holster = null

	//Give some of the raiders a pirate gun as a secondary
	if(prob(60))
		var/obj/item/secondary = new /obj/item/gun/projectile/pirate(T)
		if(!HAS_TAG(primary, TAG_HOLSTERABLE))
			holster = new new_holster(T)
			move_into(holster, nameof(holster.holstered), secondary)
		else
			player.equip_to_slot_or_del(secondary, SLOT_ID_BELT)

	if(HAS_TAG(primary, TAG_HOLSTERABLE))
		holster = new new_holster(T)
		move_into(holster, nameof(holster.holstered), primary)
	else if(!player.get_equipped_item(SLOT_ID_BELT) && HAS_TAG(primary, TAG_WEAR_BELT))
		player.equip_to_slot_or_del(primary, SLOT_ID_BELT)
	else if(!player.get_equipped_item(SLOT_ID_BACK) && HAS_TAG(primary, TAG_WEAR_BACK))
		player.equip_to_slot_or_del(primary, SLOT_ID_BACK)
	else
		player.put_in_any_hand_if_possible(primary)

	//If they got a projectile gun, give them a little bit of spare ammo
	equip_ammo(player, primary)

	if(holster)
		var/obj/item/clothing/under/uniform = player.get_equipped_item(SLOT_ID_UNIFORM)
		if(istype(uniform) && isnull(uniform.accessory_refusal(holster)))
			uniform.attackby(holster, player)
		else
			player.put_in_any_hand_if_possible(holster)

/datum/antagonist/raider/proc/equip_ammo(mob/living/carbon/human/player, obj/item/gun/gun) as null
	if(istype(gun, /obj/item/gun/projectile))
		var/obj/item/gun/projectile/bullet_thrower = gun
		if(bullet_thrower.magazine_type)
			player.equip_to_slot_or_del(new bullet_thrower.magazine_type(player), SLOT_ID_POCKET_L)
			if(prob(20)) //don't want to give them too much
				player.equip_to_slot_or_del(new bullet_thrower.magazine_type(player), SLOT_ID_POCKET_R)
		else if(bullet_thrower.ammo_type)
			var/obj/item/storage/box/ammobox = new(get_turf(player.loc))
			for(var/i in 1 to rand(3,5) + rand(0,2))
				new bullet_thrower.ammo_type(ammobox)
			player.put_in_any_hand_if_possible(ammobox)
		return
	if(istype(gun, /obj/item/gun/launcher/grenade))
		var/list/grenades /*: list(path) */ = list(
			/obj/item/grenade/empgrenade,
			/obj/item/grenade/smokebomb,
			/obj/item/grenade/flashbang
			)
		var/obj/item/storage/box/ammobox = new(get_turf(player.loc))
		for(var/i in 1 to 7)
			var/grenade_type = pick(grenades)
			new grenade_type(ammobox)
		player.put_in_any_hand_if_possible(ammobox)

/datum/antagonist/raider/proc/equip_vox(mob/living/carbon/human/player) as num

	var/uniform_type = pick(list(/obj/item/clothing/under/vox/vox_robes,/obj/item/clothing/under/vox/vox_casual))

	player.equip_to_slot_or_del(new uniform_type(player), SLOT_ID_UNIFORM)
	player.equip_to_slot_or_del(new /obj/item/clothing/shoes/magboots/vox(player), SLOT_ID_SHOES) // REPLACE THESE WITH CODED VOX ALTERNATIVES.
	player.equip_to_slot_or_del(new /obj/item/clothing/gloves/vox(player), SLOT_ID_GLOVES) // AS ABOVE.
	player.equip_to_slot_or_del(new /obj/item/clothing/mask/gas/swat/vox(player), SLOT_ID_MASK)
	player.equip_to_slot_or_del(new /obj/item/tank/vox(player), SLOT_ID_BACK)
	player.equip_to_slot_or_del(new /obj/item/flashlight(player), SLOT_ID_POCKET_R)

	rel_set(player, nameof(player.internal), locate_within(player, /obj/item/tank))
	if(istype(player.internal,/obj/item/tank) && hud_of(player)?.internals)
		hud_of(player)?.internals?.icon_state = "internal1"

	return 1

/// The /datum/antagonist/raider template, from the antag system (relations proposal wave 4: a lookup, not a stored global).
/proc/antag_raiders() as /datum/antagonist/raider
	return SSantag?.all_antag_types[MODE_RAIDER]
