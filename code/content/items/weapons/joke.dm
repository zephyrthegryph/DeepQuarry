/obj/item/squishhammer
	name = "The Short Stacker"
	desc = "Wield the power of this weapon with responsibility (God knows you won't)."
	icon = 'icons/obj/items.dmi'
	icon_state = "toyhammer"

CAPABILITIES(/obj/item/squishhammer)
	configure(item_thrown(force = 0))
	configure(item_combat(attack_verbs = list("stacked"), force = 0))

// Attack mob
/obj/item/squishhammer/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	var/is_squished = STATE_PEEK(M, tf_xform, tf_scale_x) || STATE_PEEK(M, tf_xform, tf_scale_y)
	play_sfx(src, SFX_ITEMS_HOOH)
	if(!is_squished)
		M.SetTransform(null, (M.size_multiplier * 1.2), (M.size_multiplier * 0.5))
	else
		M.ClearTransform()
		M.update_transform()
	return ITEM_INTERACT_SUCCESS

// Do not ever just leave this laying about, it will go horribly wrong!
/obj/item/squishhammer/dark
	name = "The Dark Short Stacker"
	desc = "Wield the power of this weapon with responsibility (God knows you won't)."
	icon = 'icons/obj/items.dmi'
	icon_state = "dark_hammer"

CAPABILITIES(/obj/item/squishhammer/dark)
	configure(item_thrown(force = 0))
	configure(item_combat(attack_verbs = list("stacked"), force = 0))

/obj/item/squishhammer/dark/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	..()
	if(istype(M, /mob/living/carbon/human))
		var/mob/living/carbon/human/H = M
		for(var/obj/item/organ/external/E in H.organs)
			E.fracture() // Oof, ouch, owie
	var/turf/T = M.loc
	if(isturf(T))
		gibs(T)
	return ITEM_INTERACT_SUCCESS
