////////////////////////////
//		Base Construct
////////////////////////////

/mob/living/simple_mob/construct
	icon = 'icons/mob/construct.dmi'
	name = "Construct"
	real_name = "Construct"
	desc = "A shell of stone and metal animated by a cult's power."
	tt_desc = "Error"

	icon_living = "shade"
	icon_dead = "shade_dead"

	biology = BIOLOGY_SYNTHETIC // Runed-metal shells: repaired by artificers, immune to poison and suffocation.

	ui_icons = 'icons/mob/screen1_construct.dmi'
	has_hands = 1
	hand_form = "stone manipulators"

	response_help  = "thinks better of touching"
	response_disarm = "flailed at"
	response_harm   = "punched"


	has_langs = list(LANGUAGE_GALCOM, LANGUAGE_CULT)

	has_eye_glow = TRUE

	taser_kill = FALSE

	min_oxy = 0
	max_oxy = 0
	min_tox = 0
	max_tox = 0
	min_co2 = 0
	max_co2 = 0
	min_n2 = 0
	max_n2 = 0
	minbodytemp = 0

	shock_resist = 0.1 //Electricity isn't very effective on stone, especially that from hell.
	poison_resist = 1.0



	supernatural = TRUE

	var/construct_type = "shade" as text
	var/list/construct_spells = list() /* ALLOW(instance_list): d: per-mob construct_spells, sized at creation and filled in place; mobs are few */ //: list(path /datum/spell)


/mob/living/simple_mob/construct/place_spell_in_hand(path /*: path */)
	if(!path || !ispath(path))
		return 0

	var/obj/item/spell/construct/S = new path(src)
	var/hands_blocked = FALSE

	//No hands needed for innate casts.
	if(S.cast_methods & CAST_INNATE)
		if(S.run_checks())
			S.on_innate_cast(src)

	if(get_equipped_item(SLOT_ID_HAND_L) && get_equipped_item(SLOT_ID_HAND_R)) //Make sure our hands aren't full.
		if(istype(get_equipped_item(SLOT_ID_HAND_R), /obj/item/spell)) //If they are full, perhaps we can still be useful.
			var/obj/item/spell/r_spell = get_equipped_item(SLOT_ID_HAND_R)
			if(r_spell.aspect == ASPECT_CHROMATIC) //Check if we can combine the new spell with one in our hands.
				r_spell.on_combine_cast(S, src)
		else if(istype(get_equipped_item(SLOT_ID_HAND_L), /obj/item/spell))
			var/obj/item/spell/l_spell = get_equipped_item(SLOT_ID_HAND_L)
			if(l_spell.aspect == ASPECT_CHROMATIC) //Check the other hand too.
				l_spell.on_combine_cast(S, src)
		else //Welp
			to_chat(src, span_warning("You require a free manipulator to use this power."))
			hands_blocked = TRUE

	if(!hands_blocked && S.run_checks())
		put_in_hands(S)
		return 1
	else
		spent(S)
		return 0

/mob/living/simple_mob/construct/cultify()
	return

// Each construct is numbered.
CAPABILITIES(/mob/living/simple_mob/construct)
	configure(atom_rules(armor_spec = "melee=10;bullet=10;laser=10;energy=10;bomb=10;bio=100;rad=100"))
	configure(mob_rules(faction = FACTION_CULT))
	configure(living_rules(delete_on_death = TRUE))
	configure(mob_nature(can_pain_emote = FALSE))
	setup(PROC_REF(prepare_construct_spells))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("digestable" = 0, "devourable" = 0, "can_be_drop_prey" = FALSE))
	configure(mob_movement(softfall = TRUE, hovering = TRUE, parachuting = TRUE))
	configure(mob_kind(mob_class = MOB_CLASS_DEMONIC, can_be_antagged = TRUE, death_message = "collapses in a shattered heap."))
	rolls(nameof(name), PROC_REF(roll_numbered_name))
	rolls(nameof(real_name), PROC_REF(roll_real_name), from = list(nameof(name)))

// A construct learns its spells into its spell bar at init
/// Declared setup: prepare construct spells, after the complete parent chain.
/mob/living/simple_mob/construct/proc/prepare_construct_spells() as null
	for(var/spell in construct_spells)
		src.add_spell(new spell)

/mob/living/simple_mob/construct

/mob/living/simple_mob/construct/on_death(gibbed as num)
	new /obj/item/ectoplasm (src.loc)
	..()
	ghostize()

/mob/living/simple_mob/construct/smashed_by(datum/act/hit/generic/G)
	var/mob/user = G.attacker
	if(istype(user, /mob/living/simple_mob/construct/artificer))
		var/mob/living/simple_mob/construct/artificer/A = user
		if(is_injured())
			mend(TREAT_PLATING_REPAIR, rand(A.melee_damage_lower, A.melee_damage_upper))
			mend(TREAT_WIRING_REPAIR, rand(A.melee_damage_lower, A.melee_damage_upper))
			act_message(user, src, null, MSG_OTHERS(span_infoplain(span_bold("%U%") + " mends some of %T%'s wounds.")))
		else
			to_chat(user, span_notice("\The [src] is undamaged."))
		return OP_OK
	return ..()

/mob/living/simple_mob/construct/examine(mob/user)
	. = ..(user)
	var/wellness = vitality()
	if (wellness < 1)
		if (wellness >= 0.5)
			. += span_warning("It looks slightly dented.")
		else
			. += span_boldwarning("It looks severely dented!")

//Constructs levitate, can fall from a shuttle with no harm, and are piloted by either damned spirits or some otherworldly entity. Let 'em float in space.
/mob/living/simple_mob/construct/Process_Spacemove()
	return 1

/*
// Glowing Procs
/mob/living/simple_mob/construct/proc/add_glow()
	var/image/eye_glow = image(icon,"glow-[icon_state]")
	eye_glow.plane = PLANE_LIGHTING_ABOVE
	add_overlay(eye_glow)
	set_glow(src, GLOW(2, -2, "#FFFFFF"))

/mob/living/simple_mob/construct/proc/remove_glow()
	cut_overlays()
*/
