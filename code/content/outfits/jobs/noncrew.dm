/datum/decl/hierarchy/outfit/noncrew
	name = OUTFIT_JOB_NAME(JOB_OUTSIDER)
	uniform = /obj/item/clothing/under/primitive
	shoes = /obj/item/clothing/shoes/primitive
	r_pocket = /obj/item/spacecash/ewallet
	l_pocket = /obj/item/survivalcapsule/superpose

	id_slot = SLOT_ID_ID
	id_type = /obj/item/card/id/external // No access, allows activating PDA's.

	flags = OUTFIT_HAS_BACKPACK|OUTFIT_EXTENDED_SURVIVAL|OUTFIT_COMPREHENSIVE_SURVIVAL

	headset = /obj/item/radio/headset/outsider
	headset_alt = /obj/item/radio/headset/outsider
	headset_earbud = /obj/item/radio/headset/outsider

/datum/decl/hierarchy/outfit/noncrew/post_equip(mob/living/carbon/human/H)
	..()
	var/obj/item/equipped_item = H.get_equipped_item(SLOT_ID_POCKET_R)
	if(istype(equipped_item, /obj/item/spacecash/ewallet))
		var/obj/item/spacecash/ewallet/wallet = equipped_item
		wallet.owner_name = text_or_null(H.real_name)
		wallet.set_worth(1000)

/datum/decl/hierarchy/outfit/noncrew/spacefarer
	name = OUTFIT_JOB_NAME("Spacefarer")
	uniform = /obj/item/clothing/under/rank/pilot2
	shoes = /obj/item/clothing/shoes/boots/jackboots/
	r_pocket = /obj/item/spacecash/ewallet
	l_pocket = /obj/item/survivalcapsule/superpose/shuttle
	l_hand = /obj/item/tank/jetpack/oxygen //OUTFIT_HAS_JETPACK doesnt seem to work.

	flags = OUTFIT_HAS_BACKPACK|OUTFIT_EXTENDED_SURVIVAL|OUTFIT_COMPREHENSIVE_SURVIVAL

/datum/decl/hierarchy/outfit/shadekin
	name = OUTFIT_JOB_NAME(JOB_ANOMALY)
	uniform = /obj/item/clothing/under/primitive
	shoes = /obj/item/clothing/shoes/primitive
	r_pocket = /obj/item/spacecash/ewallet
	l_pocket = /obj/item/survivalcapsule/superpose //Kind of want this removed, but I don't have the energy for this plus other kin change discussion

	id_slot = SLOT_ID_ID
	id_type = /obj/item/card/id/external // No access, allows activating PDA's.

	flags = OUTFIT_HAS_BACKPACK|OUTFIT_EXTENDED_SURVIVAL|OUTFIT_COMPREHENSIVE_SURVIVAL

/datum/decl/hierarchy/outfit/shadekin/post_equip(mob/living/carbon/human/H)
	..()
	var/obj/item/spacecash/ewallet/wallet = H.get_equipped_item(SLOT_ID_POCKET_R)
	if(istype(wallet))
		wallet.owner_name = text_or_null(H.real_name)
		wallet.set_worth(1000)
