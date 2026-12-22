/mob/living/proc/regenerate_limbs(noheal = FALSE as num, list/excluded_zones = list()) as null
	return

/mob/living/carbon/human/regenerate_limbs(noheal = FALSE as num, list/excluded_zones = list())
	var/list/zone_list /*: list(text) */ = BP_ALL
	if(length(excluded_zones))
		zone_list -= excluded_zones
	for(var/organ in zone_list)
		regenerate_limb(organ)
	for(var/obj/item/organ/external/stump/stump in organs)
		replaced_by(stump, src)

/mob/living/proc/regenerate_limb(limb_zone as text, noheal as num) as num
	return

/mob/living/carbon/human/regenerate_limb(limb_zone as text, noheal as num)
	var/obj/item/organ/external/bodypart
	if(get_organ(limb_zone))
		bodypart = get_organ(limb_zone)
		if(!bodypart.is_stump())
			return FALSE
		bodypart.removed()
		replaced_by(bodypart, src)
		bodypart = null
	var/list/organ_data = species.has_limbs[limb_zone]
	var/obj/item/organ/O = species_limb_new(organ_data, src)
	organ_data["descriptor"] = O.name

	return TRUE
