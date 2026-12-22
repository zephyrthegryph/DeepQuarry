/datum/decl/hierarchy/outfit/job
	name = "Standard Gear"
	hierarchy_type = /datum/decl/hierarchy/outfit/job

	uniform = /obj/item/clothing/under/color/grey
	shoes = /obj/item/clothing/shoes/black

	id_slot = SLOT_ID_ID
	id_type = /obj/item/card/id/civilian
	pda_slot = SLOT_ID_BELT
	pda_type = /obj/item/pda

	flags = OUTFIT_HAS_BACKPACK

	headset = /obj/item/radio/headset
	headset_alt = /obj/item/radio/headset/alt
	headset_earbud = /obj/item/radio/headset/earbud

/// For job outfits, access comes from the /datum/job matching the rank string.
/// Derived outfits can override this proc alone when they need different access
/// without rewriting the full equip_id() chain.
/datum/decl/hierarchy/outfit/job/assign_access(obj/item/card/id/C, rank as text)
	var/datum/job/J = SSjob.get_job(rank)
	if(J)
		C.set_access(J.get_access())

/datum/decl/hierarchy/outfit/job/equip_id(mob/living/carbon/human/H, rank as text, assignment as text)
	var/obj/item/card/id/C = ..()
	if(!C)
		return
	if(H.mind)
		var/datum/mind/M = H.mind
		if(M.initial_account())
			var/datum/money_account/A = M.initial_account()
			C.set_associated_account_number(A.account_number)
	return C
