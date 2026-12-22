/obj/item/organ/internal/appendix
	name = "appendix"
	icon_state = "appendix"
	parent_organ = BP_GROIN
	organ_tag = "appendix"
	var/inflamed = 0 as num
	var/inflame_progress = 0 as num

/mob/living/carbon/human/proc/appendicitis() as num
	// The template is detached and unreferenced once the body holds its copy.
	return force_contagion(new /datum/affliction/contagion/appendicitis)

/*
/obj/item/organ/internal/appendix/organ_tick(cycles as num)
	..()

	if(!inflamed || !owner)
		return

	if(++inflame_progress > 200)
		++inflamed
		inflame_progress = 0

	if(inflamed > 1)
		if(prob(3))
			owner.injure(INJURY_TOXIN, 1, flags = INJURE_SILENT)
	if(inflamed > 2)
		if(prob(1))
			owner.vomit()
	if(inflamed > 3)
		if(prob(1))
			owner.status_at_least(STAT_WEAKENED, 10)

			var/obj/item/organ/external/groin = owner.get_organ(BP_GROIN)
			owner.injure(INJURY_TOXIN, 25, flags = INJURE_SILENT)
			groin.add_wound(new /datum/affliction/wound/internal_bleeding(groin, 20))
			groin.update_damages()
			inflamed = 1
*/
/obj/item/organ/internal/appendix/removed()
	if(inflamed)
		set_icon_state("[initial(icon_state)]inflamed")
		name = "inflamed appendix"
	..()

// When this organ's organ_tick() has nothing to do: the organ clock may park (/obj/item/organ/proc/life_step_idle()).
/obj/item/organ/internal/appendix/life_step_idle()
	return ..() && !inflamed
