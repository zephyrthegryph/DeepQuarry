
/datum/antagonist/deathsquad
	id = MODE_DEATHSQUAD
	role_type = BE_OPERATIVE
	role_text = "Death Commando"
	role_text_plural = "Death Commandos"
	welcome_text = "You work in the service of corporate Asset Protection, answering directly to the Board of Directors."
	antag_sound = 'sound/effects/antag_notice/deathsquid_alert.ogg'
	landmark_id = "Commando"
	flags = ANTAG_OVERRIDE_JOB | ANTAG_OVERRIDE_MOB | ANTAG_HAS_NUKE | ANTAG_HAS_LEADER
	default_access = list(ACCESS_CENT_GENERAL, ACCESS_CENT_SPECOPS, ACCESS_CENT_LIVING, ACCESS_CENT_STORAGE)
	antaghud_indicator = "huddeathsquad"

	hard_cap = 4
	hard_cap_round = 8
	initial_spawn_req = 4
	initial_spawn_target = 6

	var/deployed = 0 as num

/datum/antagonist/deathsquad/New(no_reference)
	..()

/datum/antagonist/deathsquad/attempt_spawn()
	if(..())
		deployed = 1

/datum/antagonist/deathsquad/equip(mob/living/carbon/human/player)
	if(!..())
		return

	if (player.mind == leader())
		player.equip_to_slot_or_del(variant_new(VARIANT(/obj/item/clothing/under/rank/centcom_officer), player), SLOT_ID_UNIFORM)
	else
		player.equip_to_slot_or_del(new /obj/item/clothing/under/color/green(player), SLOT_ID_UNIFORM)

	player.equip_to_slot_or_del(new /obj/item/clothing/shoes/boots/swat(player), SLOT_ID_SHOES)
	player.equip_to_slot_or_del(new /obj/item/clothing/gloves/swat(player), SLOT_ID_GLOVES)
	player.equip_to_slot_or_del(new /obj/item/clothing/glasses/thermal(player), SLOT_ID_EYES)
	player.equip_to_slot_or_del(new /obj/item/clothing/mask/gas/swat(player), SLOT_ID_MASK)
	if (player.mind == leader())
		player.equip_to_slot_or_del(new /obj/item/pinpointer(player), SLOT_ID_POCKET_L)
		player.equip_to_slot_or_del(new /obj/item/disk/nuclear(player), SLOT_ID_POCKET_R)
	else
		player.equip_to_slot_or_del(new /obj/item/plastique(player), SLOT_ID_POCKET_L)
	player.equip_to_slot_or_del(new /obj/item/gun/projectile/revolver/mateba(player), SLOT_ID_BELT)
	player.equip_to_slot_or_del(new /obj/item/gun/energy/pulse_rifle(player), SLOT_ID_HAND_R)
	player.equip_to_slot_or_del(new /obj/item/rig/ert/assetprotection(player), SLOT_ID_BACK)
	player.equip_to_slot_or_del(new /obj/item/melee/energy/sword(player), SLOT_ID_SUIT_STORAGE)

	var/obj/item/card/id/id = create_id("Asset Protection", player)
	if(id)
		id.include_access(SSaccess.get_all_station_access())
		id.set_icon_state("centcom")
	create_radio(DTH_FREQ, player)

/datum/antagonist/deathsquad/update_antag_mob(datum/mind/player)

	..()

	var/syndicate_commando_rank
	if(leader() && player == leader())
		syndicate_commando_rank = pick("Corporal", "Sergeant", "Staff Sergeant", "Sergeant 1st Class", "Master Sergeant", "Sergeant Major")
	else
		syndicate_commando_rank = pick("Lieutenant", "Captain", "Major")

	var/syndicate_commando_name = pick(GLOB.last_names)

	player.set_name("[syndicate_commando_rank] [syndicate_commando_name]")
	player.current.name = player.name
	player.current.set_real_name(player.current.name)

	var/mob/current_mob = player.current
	if(istype(current_mob, /mob/living/carbon/human))
		var/mob/living/carbon/human/H = current_mob
		H.set_gender(pick(MALE, FEMALE))
		H.bio.age = rand(25,45)
		H.dna.ready_dna(H)

	return

/datum/antagonist/deathsquad/create_antagonist()
	if(..() && !deployed)
		deployed = 1

/// The /datum/antagonist/deathsquad template, from the antag system (relations proposal wave 4: a lookup, not a stored global).
/proc/antag_deathsquad() as /datum/antagonist/deathsquad
	return SSantag?.all_antag_types[MODE_DEATHSQUAD]
