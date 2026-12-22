// Let's get some REAL contraband stuff in here. Because come on, getting brigged for LIPSTICK is no fun.
//
// Includes drug powder.
//
// Illicit drugs~
/obj/item/storage/pill_bottle/happy
	name = "bottle of Happy pills"
	desc = "Highly illegal drug. When you want to see the rainbow."
	wrapper_color = COLOR_PINK
	starts_with = list(/obj/item/reagent_containers/pill/happy = 7)

/obj/item/storage/pill_bottle/zoom
	name = "bottle of Zoom pills"
	desc = "Highly illegal drug. Trade brain for speed."
	wrapper_color = COLOR_BLUE
	starts_with = list(/obj/item/reagent_containers/pill/zoom = 7)

/obj/item/reagent_containers/glass/beaker/vial/random

// A found vial is sealed.
CAPABILITIES(/obj/item/reagent_containers/glass/beaker/vial/random)
	configure(reagent_container(starts_open = FALSE))
	rolls(nameof(vial_recipe), PROC_REF(roll_recipe))
	configure(reagents(contents_from = nameof(vial_recipe)))
	derives(nameof(desc), PROC_REF(contents_desc))

TYPE_TABLE_DECLARE(/obj/item/reagent_containers/glass/beaker/vial/random, random_vial_reagents, list(list(REAGENT_ID_WATER = 15) = 1, list(REAGENT_ID_CLEANER = 15) = 1)) //: list(path = list(list(text = num) = num))

/obj/item/reagent_containers/glass/beaker/vial/random/toxin

TYPE_TABLE(/obj/item/reagent_containers/glass/beaker/vial/random/toxin, random_vial_reagents, list( \
		list(REAGENT_ID_MINDBREAKER = 10, REAGENT_ID_BLISS = 20)	= 3, \
		list(REAGENT_ID_CARPOTOXIN = 15)							= 2, \
		list(REAGENT_ID_IMPEDREZENE = 15)						= 2, \
		list(REAGENT_ID_ZOMBIEPOWDER = 10)						= 1))

/// The rolled recipe it is filled with (reagents(contents_from =)).
/obj/item/reagent_containers/glass/beaker/vial/random/var/tmp/list/vial_recipe //: list(text = num)

/// Rolled before init (rolls()): one of the type's weighted recipes.
/obj/item/reagent_containers/glass/beaker/vial/random/proc/roll_recipe(datum/roller/R) as /list /*returns: list(text = num)*/
	return R.weighted(TYPE_TABLE_GET(src, random_vial_reagents))

/// The label names what it holds (derives(), at init, after it is filled).
/obj/item/reagent_containers/glass/beaker/vial/random/proc/contents_desc() as text
	var/list/names /*: list(text) */ = list()
	for(var/datum/reagent/R in reagents.reagent_list)
		names += R.name
	return "Contains [english_list(names)]."

//
// Drug Powder
//
/obj/item/reagent_containers/powder
	name = "powder"
	desc = "A powdered form of... something."
	icon = 'icons/obj/chemical.dmi'
	icon_state = "powder"
	item_state = "powder"
	amount_per_transfer_from_this = 2
	max_transfer_amount = 2
	min_transfer_amount = 1
	w_class = ITEMSIZE_TINY
	volume = 50

/obj/item/reagent_containers/powder/examine(mob/user)
	if(reagents)
		var/datum/reagent/R = reagents.get_master_reagent()
		desc = "A powdered form of what appears to be [R.name]. There's about [reagents.total_volume] units here."
	return ..()

/obj/item/reagent_containers/powder/proc/get_appearance() as null
	/// Names and colors based on dominant reagent.
	if (reagents.reagent_list.len > 0)
		set_color(reagents.get_color())
		var/datum/reagent/R = reagents.get_master_reagent()
		var/new_name = lowertext(R.name)
		name = "powdered [new_name]"

/// Snorting.

// A powder is a sealed holder of its volume; a straw or a rolling paper used on it snorts a little (two units, into the blood of somebody who is flesh).
CAPABILITIES(/obj/item/reagent_containers/powder)
	setup(PROC_REF(get_appearance))
	reagent_container(
		volume = nameof(volume),
		needle = TRUE,
		sealed = TRUE,
		shows_contents = FALSE,
		transfer_default = nameof(amount_per_transfer_from_this),
		transfer_min = nameof(min_transfer_amount),
		transfer_max = nameof(max_transfer_amount))
	op("snort", inputs(item(/obj/item/glass_extra/straw), item(/obj/item/reagent_containers/rollingpaper)), label("Snort it"),
		needs(req(PROC_REF(snorter_is_human))), then(PROC_REF(snorted)))

MSG_DEF_SELF(powder/not_flesh, "You have to be fleshy to snort the naughty drugs.")

/obj/item/reagent_containers/powder/proc/snorter_is_human(datum/act/op/A) /*returns: path*/
	return (ishuman(A.actor)) ? null : MSG(powder/not_flesh)

/// A little is snorted: into the blood; the powder is used up with the last of it.
/obj/item/reagent_containers/powder/proc/snorted(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	act_message(user, src, others = span_warning("%U% snorts %T% with [W]!"))
	play_sfx(loc, SFX_EFFECTS_SNORT)
	if(reagents)
		reagents.trans_to_mob(user, amount_per_transfer_from_this, CHEM_BLOOD)
	if(!reagents.total_volume) /// Did we use all of it?
		consume(src, user)
	return OP_OK

////// End powder. /////////


/obj/item/stolenpackage
	name = "stolen package"
	desc = "What's in the box?"
	icon = 'icons/obj/storage.dmi'
	icon_state = "deliverycrate5"
	item_state = "table_parts"
	w_class = ITEMSIZE_HUGE

CAPABILITIES(/obj/item/stolenpackage)
	op("self", in_hand(), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/stolenpackage/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	// Another way of doing this. Commented out because the other method is better for this application.
	/*var/spawn_chance = rand(1,100)
	switch(spawn_chance)
		if(0 to 49)
			new /obj/random/gun/guarenteed(user.loc)
			to_chat(user, "You got a thing!")
		if(50 to 99)
			new /obj/item/bikehorn/rubberducky(user.loc)
			new /obj/item/bikehorn(user.loc)
			to_chat(user, "You got two things!")
		if(100)
			to_chat(user, "The box contained nothing!")
			return TRUE
	*/
	var/loot = pick(/obj/effect/landmark/costume,
					/obj/item/clothing/glasses/thermal,
					/obj/item/clothing/gloves/combat,
					/obj/item/clothing/head/bearpelt,
					/obj/item/clothing/mask/balaclava,
					/obj/item/clothing/mask/horsehead,
					/obj/item/clothing/mask/muzzle,
					/obj/item/clothing/suit/armor/heavy,
					/obj/item/clothing/suit/armor/laserproof,
					/obj/item/clothing/suit/armor/vest,
					/obj/item/chameleon,
					/obj/item/pda/clown,
					/obj/item/pda/mime,
					/obj/item/pda/syndicate,
					/obj/item/mecha_parts/chassis/phazon,
					/obj/item/mecha_parts/part/phazon_head,
					/obj/item/mecha_parts/part/phazon_left_arm,
					/obj/item/mecha_parts/part/phazon_left_leg,
					/obj/item/mecha_parts/part/phazon_right_arm,
					/obj/item/mecha_parts/part/phazon_right_leg,
					/obj/item/mecha_parts/part/phazon_torso,
					/obj/item/circuitboard/mecha/phazon/targeting,
					/obj/item/circuitboard/mecha/phazon/peripherals,
					/obj/item/circuitboard/mecha/phazon/main,
					/obj/item/bodysnatcher,
					/obj/item/bluespace_harpoon,
					/obj/item/clothing/accessory/permit/gun,
					/obj/item/perfect_tele,
					/obj/item/sleevemate,
					/obj/item/disk/nifsoft/compliance,
					/obj/item/implanter/compliance,
					VARIANT(/obj/item/seeds/ambrosiadeusseed),
					VARIANT(/obj/item/seeds/ambrosiavulgarisseed),
					VARIANT(/obj/item/seeds/libertymycelium),
					VARIANT(/obj/fiftyspawner/platinum),
					/obj/item/toy/nanotrasenballoon,
					/obj/item/toy/syndicateballoon,
					/obj/item/aiModule/syndicate,
					/obj/item/book/manual/wiki/engineering_hacking,
					/obj/item/card/emag,
					/obj/item/card/emag_broken,
					/obj/item/card/id/syndicate,
					/obj/item/poster,
					/obj/item/disposable_teleporter,
					/obj/item/grenade/flashbang/clusterbang,
					/obj/item/grenade/flashbang/clusterbang,
					/obj/item/grenade/spawnergrenade/spesscarp,
					/obj/item/melee/energy/sword,
					/obj/item/melee/telebaton,
					/obj/item/pen/reagent/paralysis,
					/obj/item/pickaxe/diamonddrill,
					/obj/item/reagent_containers/food/drinks/bottle/pwine,
					/obj/item/reagent_containers/food/snacks/carpmeat,
					/obj/item/reagent_containers/food/snacks/clownstears,
					/obj/item/reagent_containers/food/snacks/xenomeat,
					/obj/item/reagent_containers/glass/beaker/neurotoxin,
					/obj/item/rig/combat,
					/obj/item/shield/energy,
					/obj/item/stamp/centcomm,
					/obj/item/stamp/solgov,
					/obj/item/storage/fancy/cigar/havana,
					/obj/item/xenos_claw,
					/obj/random/contraband,
					/obj/random/contraband,
					/obj/random/contraband,
					/obj/random/contraband,
					/obj/random/weapon/guarenteed)
	// A random spawner entry rolls its own declaration (loot_spawn).
	loot_spawn(loot, user.loc)
	to_chat(user, "You unwrap the package.")
	consume(src, user)
	return TRUE

/obj/item/miscdisc
	name = "strange artefact"
	desc = "A large disc-shaped item, with a red, opaque crystal embedded in the center. It is some what heavy. There are indentations along the ring of the disc. Alien scripture lines the disc."
	icon_state = "wahdisc"
	icon = 'icons/obj/contraband_vr.dmi'
	w_class = ITEMSIZE_NORMAL

CAPABILITIES(/obj/item/miscdisc)
	op("self", in_hand(), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/miscdisc/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, "As you hold the large disc in your open palm, fingers cusped around the edge, the crystal embedded in the item begins to vibrate. It lifts itself from the disc a few cenimetres, before beginning to glow with a bright red light. The glow lasts for a few seconds, before the crystal embeds itself back into the disc with a quick snap.")
	return TRUE


/obj/item/contraband
	name = "contraband"
	desc = "A tightly sealed package. Dare to look inside?"
	icon = 'icons/obj/storage.dmi'
	icon_state = "deliverycrate5"
	item_state = "table_parts"
	w_class = ITEMSIZE_HUGE

CAPABILITIES(/obj/item/contraband)
	op("unwrap", in_hand(), label("Unwrap"), then(PROC_REF(unwrapped)))

/// Using the package in the hand opens it: what was inside lands in that hand.
/obj/item/contraband/proc/unwrapped(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!consume(src, user))
		return OP_REFUSED
	var/contraband = pick(
		/obj/item/reagent_containers/glass/beaker/vial/macrocillin,
		/obj/item/reagent_containers/glass/beaker/vial/microcillin,
		/obj/item/gun/energy/sizegun/not_advanced,
		/obj/item/clothing/mask/muzzle,
		/obj/item/pda/clown,
		/obj/item/pda/mime,
		/obj/item/storage/fancy/cigar/havana,
		/obj/item/card/emag_broken,
		/obj/item/sleevemate,
		/obj/item/disk/nifsoft/compliance,
		VARIANT(/obj/item/seeds/ambrosiadeusseed),
		VARIANT(/obj/item/seeds/ambrosiavulgarisseed),
		/obj/item/bodysnatcher)

	user.put_in_hands(new contraband(user.loc))
	to_chat(user, "You unwrap the package.")
	return OP_OK
