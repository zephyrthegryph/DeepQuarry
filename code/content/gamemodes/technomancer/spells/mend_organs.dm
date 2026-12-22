/datum/technomancer/spell/mend_organs
	name = "Mend Internals"
	desc = "Greatly heals the target's wounds, both external and internal.  Restores internal organs to functioning states, even if \
	robotic, reforms bones, patches internal bleeding, and restores missing blood."
	spell_power_desc = "Healing amount increased."
	cost = 100
	obj_path = /obj/item/spell/mend_organs
	ability_icon_state = "tech_mendwounds"
	category = SUPPORT_SPELLS

/obj/item/spell/mend_organs
	name = "great mend wounds"
	desc = "A walking medbay is now you!"
	icon_state = "mend_wounds"
	cast_methods = CAST_MELEE
	aspect = ASPECT_BIOMED

CAPABILITIES(/obj/item/spell/mend_organs)
	configure(light_glow(color = "#FF5C5C"))

/obj/item/spell/mend_organs/on_melee_cast(atom/hit_atom, mob/living/user, def_zone as text)
	if(isliving(hit_atom))
		var/mob/living/L = hit_atom
		var/heal_power = calculate_spell_power(40)
		L.mend(TREAT_TISSUE_REPAIR, heal_power)
		L.mend(TREAT_BURN_CARE, heal_power)
		user.adjust_instability(5)
		L.adjust_instability(5)

		if(ishuman(hit_atom))
			var/mob/living/carbon/human/H = hit_atom

			user.adjust_instability(5)
			L.adjust_instability(5)

			for(var/obj/item/organ/internal/O in H.internal_organ_list())
				if(O.damage > 0) // Fix internal damage
					H.mend(TREAT_RESTORATION, heal_power / 2, O)
				if(O.damage <= 5 && O.organ_tag == O_EYES) // Fix eyes
					H.set_sdisabilities(H.sdisabilities & (~BLIND))

			for(var/obj/item/organ/external/O in H.organs) // Fix limbs
				if(O.is_robotic()) // No robot parts for this.
					continue
				H.mend(TREAT_BURN_CARE, heal_power / 4, O)

			for(var/obj/item/organ/E in H.damaged_limbs()) // Fix bones
				var/obj/item/organ/external/affected = E
				if(affected.is_fractured())
					affected.mend_fracture()

				for(var/datum/affliction/wound/internal_bleeding/W in affected.get_wounds()) // Fix IB
					affected.remove_wound(W)

			H.restore_blood() // Fix bloodloss
		consume(src, user)
