/mob/living/simple_mob/vore/cryptdrake
	name = "crypt drake"
	desc = "A massive drake-like creature with dark purple scales and a seemingly exposed skull."
	tt_desc = "Draconis necrotis"
	icon = 'icons/mob/vore128x64.dmi'
	icon_dead = "cryptdrake-dead"
	icon_living = "cryptdrake"
	icon_state = "cryptdrake"
	icon_rest = "cryptdrake"
	vis_height = 92
	melee_damage_lower = 20
	melee_damage_upper = 15
	friendly = list("nudges", "sniffs on", "rumbles softly at", "nuzzles")
	default_pixel_x = -48
	pixel_x = -48
	pixel_y = 0
	response_help = "bumps"
	response_disarm = "shoves"
	response_harm = "bites"
	movement_cooldown = -1
	harm_intent_damage = 10
	melee_damage_lower = 10
	melee_damage_upper = 20
	endurance = 1000
	attacktext = list("mauled")
	see_in_dark = 8
	minbodytemp = 0
	mount_offset_y = 32
	mount_offset_x = -16
	can_buckle = TRUE
	max_tox = 0 // immune to poison

	special_attack_min_range = 2
	special_attack_max_range = 4
	special_attack_cooldown = 30 SECONDS

	var/leap_warmup = 2 SECOND as num // How long the leap telegraphing is.
	var/leap_sound = SFX_WEAPONS_SPIDERLUNGE as text

/mob/living/simple_mob/vore/cryptdrake

	vore_bump_chance = 25
	vore_digest_chance = 50
	vore_escape_chance = 5
	vore_pounce_chance = 100
	vore_active = 1
	vore_icons = 2
	vore_icons = SA_ICON_LIVING | SA_ICON_REST
	swallowTime = 50
	vore_ignores_undigestable = TRUE
	vore_default_mode = DM_DIGEST
	vore_pounce_maxhealth = 125
	vore_bump_emote = "tries to devour"

CAPABILITIES(/mob/living/simple_mob/vore/cryptdrake)
	configure(mob_rules(faction = FACTION_DRAGON))
	configure(living_rules(vore_capacity = 2))
	configure(buckle_rules(max_mobs = 1, movable = TRUE, lying = FALSE))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE))
	verb_entry(/mob/living/simple_mob/proc/animal_mount, login = TRUE)
	verb_entry(/mob/living/proc/toggle_rider_reins, login = TRUE)

/mob/living/simple_mob/vore/cryptdrake/Login()
	. = ..()
	if(!riding_datum)
		rel_set(src, nameof(riding_datum), new /datum/riding/simple_mob(src))
	movement_cooldown = -1

/mob/living/simple_mob/vore/cryptdrake/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "stomach"
	B.desc = "The enormous beast snaps it's boney jaws around your form, effortlessly lifting you from the ground. Throwing it's head backwards, your body is tossed up momentarily as the maw parts wider, only for you to descend rapidly moments later. You're caught in the creature's throat for a moment, contracting dark purple flesh holding tightly onto you, there's no going back at this point. The peristaltic motions squeeze you down this tunnel towards your final destination, where you're soon relieved of the intense squelching to be pushed into a move flexible, stretching chamber. Immediately coated in caustic oozes, the world around you seems more than eager to ensure that you're soaked over every inch, wrinkled walls twisting and grinding around your body. The drake's stomach clenches and compresses over you rhythmically, attempting to eagerly add you to the soup of fluids that fill this sloshing gut. Omnipresent sounds of groaning, gurgling and burbling bodily functions signify just how active this process already is."
	B.set_vore_sound("Tauric Swallow")
	B.set_release_sound("Pred Escape")
	B.set_mode_flags(DM_FLAG_THICKBELLY)
	B.set_fancy_vore(1)
	B.set_selective_preference(DM_DIGEST)
	B.set_vore_verb("devour")
	B.set_digest_brute(3)
	B.set_digest_burn(2)
	B.set_digest_oxy(0)
	B.set_digestchance(50)
	B.set_absorbchance(0)
	B.set_escapechance(3)
	B.escape_stun = 5
	B.set_contamination_color("grey")
	B.set_contamination_flavor("Wet")
	B.own_emote_lists()
	B.set_emote_lists_at(DM_DIGEST, list(
		"The drake growls in annoyance before clenching those wrinkled walls tight against your form, grinding away at you!",
		"As the beast wanders about, you're forced to slip and slide around amidst a pool of thick digestive goop, sinking briefly into the thick, heavy walls!",
		"You can barely hear the drake let out a pleased rumble as its stomach eagerly gurgles around its newfound meal!",
		"As the thinning air begins to make you feel dizzy, menacing bworps and grumbles fill that dark, constantly shifting organ!",
		"The constant, rhythmic kneading and massaging starts to take its toll along with the muggy heat, making you feel weaker and weaker!",
		"The drake happily wanders around while digesting its meal, almost like it is trying to show off the hanging gut you've given it. Not like it made much of a difference on his already borderline obese form anyway~"))

/mob/living/simple_mob/vore/cryptdrake/do_special_attack(atom/A, stance as num)	//Mostly copied from hunter.dm
	if(!isliving(A))
		return FALSE
	var/mob/living/L = A
	if(!pref_allowed(L, src, PREF_DEVOUR) || !pref_allowed(L, src, PREF_MOB_VORE) || !pref_allowed(L, src, PREF_SPONT_PREY) || !pref_allowed(L, src, PREF_THROW_VORE) || motion_of(L).unacidable)
		return FALSE

	ai_busy_begin()
	act_message(src, null, null, MSG_OTHERS(span_warning("%U%'s eyes flash ominously!")))
	to_chat(L, span_danger("\The [src] focuses on you!"))
	// Telegraph, since getting stunned suddenly feels bad.
	do_windup_animation(A, leap_warmup)
	after(src, leap_warmup, PROC_REF(do_special_attack_1), with = list(L), keeps_dead = TRUE) // For the telegraphing.


/mob/living/simple_mob/vore/cryptdrake/proc/do_special_attack_1(mob/living/L) as num

	if(!L || L.z != z)	//Make sure you haven't disappeared to somewhere we can't go
		ai_busy_end()
		return FALSE

	// Do the actual leap.
	set_status_flags(status_flags | LEAPING) // Lets us pass over everything.
	visible_message(span_critical("\The [src] leaps at \the [L]!"))
	throw_at(get_step(L, get_dir(src, L)), special_attack_max_range+1, 1, src)
	playsound(src, leap_sound, 75, 1)

	after(src, 0.5 SECONDS, PROC_REF(do_special_attack_2), with = list(L), keeps_dead = TRUE) // For the throw to complete. It won't hold up the AI ticker due to waitfor being false.

/mob/living/simple_mob/vore/cryptdrake/proc/do_special_attack_2(mob/living/L) as null

	if(status_flags & LEAPING)
		set_status_flags(status_flags & ~LEAPING) // Revert special passage ability.

	ai_busy_end()
	if(L && Adjacent(L))	//We leapt at them but we didn't manage to hit them, let's see if we're next to them
		L.status_at_least(STAT_WEAKENED, 2)	//get knocked down, idiot

/mob/living/simple_mob/vore/cryptdrake/albedo //A slight variation of the cryptdrake requested for an event with glowing eyes
	icon_dead = "cryptdrake_albedo-dead"
	icon_living = "cryptdrake_albedo"
	icon_state = "cryptdrake_albedo"
	icon_rest = "cryptdrake_albedo"
	has_eye_glow = TRUE
