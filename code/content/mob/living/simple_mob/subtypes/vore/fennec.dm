/datum/category_item/catalogue/fauna/fennec
	name = "Wildlife - Fennec"
	desc = "Classification: Vulpes zerda maxima\
	<br><br>\
	The fennec fox is a small crepuscular fox native to Earth in Sol that nearly went extinct in the 2030s.\
	Through conservation efforts and the rise of space colonies, the Fennec was brought back from the brink \
	and is now labeled as 'Least Concern'. During the expansionist periods, fennecs were brought with \
	colonists as a means of companionship and as a ecosystem modifier for desert worlds. \
	Virgo 4 fennecs are upwards of five times larger than their Sol cousins and consequently \
	have a larger appetite. Their diet mainly consists of whatever small creatures that they manage to scrounge from \
	the sands of Virgo 4, however they have been known to hunt larger prey in desperate times.\
	<br>\
	Fennec foxes reach sexual maturity at around nine months and mate between January and April \
	They usually breed only once per year. After mating, the male becomes very aggressive and protects \
	the female, provides her with food during pregnancy and lactation.\
	<br>\
	Virgo fennecs have been observed to be passive and do not actively hunt large prey as their bodies have \
	grown accustomed to less available food sources. However, travellers are still cautioned on approaching \
	them as Virgo Fennec have been known to swallow prey whole depending on the prey's size."
	value = CATALOGUER_REWARD_TRIVIAL

/mob/living/simple_mob/vore/fennec
	name = "fennec" //why isn't this in the fox file, fennecs are foxes silly.
	desc = "It's a dusty big-eared sandfox! Adorable!"
	tt_desc = "Vulpes zerda maxima"

	icon_state = "fennec"
	icon_living = "fennec"
	icon_dead = "fennec_dead"
	icon_rest = "fennec_rest"
	icon = 'icons/mob/vore.dmi'

	endurance = 30

	response_help = "pats"
	response_disarm = "gently pushes aside"
	response_harm = "hits"


	harm_intent_damage = 5
	melee_damage_lower = 1
	melee_damage_upper = 3
	attacktext = list("bapped")



CAPABILITIES(/mob/living/simple_mob/vore/fennec)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/fauna/fennec)))
	configure(mob_rules(faction = FACTION_FENNEC))
	configure(living_rules(species_sounds = "Vulpine"))
	configure(living_rules(say_list_type = /datum/say_list/fennec))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/meat/fox, meat_amount = 2))
	configure(mob_nature(pain_1p = list("yelp", "whine", "bark", "growl"), pain_3p = list("yelps", "whines", "barks", "growls")))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("allow_mind_transfer" = TRUE))

// Activate Noms!
/mob/living/simple_mob/vore/fennec
	vore_active = 1
	vore_bump_chance = 10
	vore_bump_emote	= "playfully lunges at"
	vore_pounce_chance = 40
	vore_default_mode = DM_HOLD
	vore_icons = SA_ICON_LIVING

/mob/living/simple_mob/vore/fennec/load_default_bellies()
	. = ..()

	var/obj/belly/B = vore_selected_of(src)
	B.name = "stomach"
	B.desc = "Warm, slick, and wet. You're somewhere hot, tight, and very cramped, unless you happen to somehow be smaller than the fennec you're in! It's hard to see, as rippling pink walls clench and smother over your form. If you don't want to be here, a newspaper from a friend ought to get you out. ...right?"
	B.set_vore_sound("Tauric Swallow")
	B.set_release_sound("Pred Escape")
	B.set_fancy_vore(TRUE)
	B.set_belly_fullscreen_color("#c47cb4")
	B.set_belly_fullscreen("VBOanim_belly1")

/datum/say_list/fennec
	speak = list("SKREEEE!","Chrp?","Ararrrararr.")
	emote_hear = list("screEEEEeeches!","chirps.")
	emote_see = list("earflicks","sniffs at the ground")

// LORG FEN
/datum/category_item/catalogue/fauna/fennec_huge
	name = "Wildlife - Fennec??"
	desc = "Classification: Vulpes zerda megaxia\
	<br><br>This is an unreasonably large fennec..."
	value = CATALOGUER_REWARD_HARD

/mob/living/simple_mob/vore/fennec/huge
	icon = 'icons/mob/vore100x100.dmi'
	icon_rest = null

	// LORG
	endurance = 500
	harm_intent_damage = 40
	melee_damage_lower = 20
	melee_damage_upper = 60
	grab_resist = 100
	movement_cooldown = -1
	melee_miss_chance = 10

	pixel_x = -32
	default_pixel_x = -32

	// If you're immune to digestion, they can't digest you anyway!
	vore_ignores_undigestable = TRUE
	vore_default_mode = DM_DIGEST
	vore_icons = 0

	// Handled in apply_attack
	vore_pounce_successrate = 100
	vore_pounce_chance = 0
	vore_bump_emote	= "quickly snatches up"

	attacktext = list("stomped","kicked")
	friendly = list("pet pats", "pats the head of")

	response_help = "pats the paw of"
	response_disarm = "somehow shoves aside"

	var/autodoom = TRUE as num

CAPABILITIES(/mob/living/simple_mob/vore/fennec/huge)
	configure(living_rules(vore_capacity = 5))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("devourable" = FALSE))
	configure(mob_kind(mob_class = MOB_CLASS_HUMANOID))
	configure(mob_movement(bump = HEAVY))

/// The huge fennec's shadow under its body.
/mob/living/simple_mob/vore/fennec/huge/draw(datum/look/look)
	..()
	look.overlay(look_overlay_image(icon, "shadow", BELOW_MOB_LAYER, MOB_PLANE, appearance_flags = (RESET_COLOR|RESET_TRANSFORM)))

/mob/living/simple_mob/vore/fennec/huge/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "Stomach"
	B.desc = "The slimy wet insides of a rather large fennec! Not quite as clean as the fen on the outside."
	B.human_prey_swallow_time = 5
	B.nonhuman_prey_swallow_time = 5

	/* todo
	B.own_emote_lists()
	B.emote_lists[DM_HOLD] = list()
	B.own_emote_lists()
	B.emote_lists[DM_DIGEST] = list()
	B.digest_messages_prey = list()
	*/

/mob/living/simple_mob/vore/fennec/huge/on_death(gibbed as num)
	pref_set(src, PREF_DEVOUR, PREF_YES)
	return ..()

/mob/living/simple_mob/vore/fennec/huge/apply_attack(atom/A, damage_to_do as num, stance = I_HURT as text)
	// We may stomp or instanom in combat
	if(autodoom && isliving(A) && (damage_to_do >= (melee_damage_upper*0.9)))
		var/mob/living/L = A
		if(will_eat(L))
			var/obj/belly/B = vore_organs[1]
			automatic_custom_emote(message = "snatches and devours [L]!")
			B.nom_atom(L)
			ai_brain?.find_target()  // recalc primary threat now that prey is in belly
			return
		else if(L.get_effective_size(TRUE) <= 0.5 && pref_allowed(L, src, PREF_STEP))
			automatic_custom_emote(message = "stomps [L] into oblivion!")
			L.gib()
			return
		else
			return ..()
	return ..()

