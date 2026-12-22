
// Reorganized and somewhat cleaned up.
// AI code has been made into a datum, inside the AI module folder.

/mob/living/simple_mob
	// footsteps (footstep() in its CAPABILITIES)
	name = "animal"
	desc = ""
	icon = 'icons/mob/animal.dmi'
	endurance = 20

	// Generally we don't want simple_mobs to get displaced when bumped into due to it trivializing combat with windup attacks.
	// Some subtypes allow displacement, like passive animals.



	var/tt_desc = null as text|null //Tooltip description

	//Settings for played mobs
	var/draws_life_state = TRUE as num		// FALSE: the type keeps its mapped icon_state and its base draw adds no life state, hands, fullness, pounce or eyes
	var/has_hands = 0 as num				// Set to 1 to enable the use of hands and the hands hud
	var/humanoid_hands = 0 as num			// Can a player in this mob use things like guns or AI cards?
	var/hand_form = "hands" as text			// Used in IsHumanoidToolUser. 'Your X are not fit-'.
	var/list/hud_gears /* Slots to show on the hud (typically none) */ //: list(/atom/movable/screen)
	var/ui_icons					/* Icon file path to use for the HUD, otherwise generic icons are used */ //: /icon|null
	var/player_msg as text|null					// Message to print to players about 'how' to play this mob on login.

	//Mob icon/appearance settings
	var/icon_living = "" as text|null			// The iconstate if we're alive, required
	var/icon_dead = "" as text|null				// The iconstate if we're dead, required
	var/icon_gib = "generic_gib" as text|null	// The iconstate for being gibbed, optional. Defaults to a generic gib animation.
	var/icon_rest = null as text|null			// The iconstate for resting, optional
	var/has_eye_glow = FALSE as num		// If true, adds an overlay over the lighting plane for [icon_state]-eyes.
	var/custom_eye_color = null //: text|null

	//Mob talking settings
	universal_speak = 0				// Can all mobs in the entire universe understand this one?
	var/has_langs = list(LANGUAGE_GALCOM) /* Text name of their language if they speak something other than galcom. They speak the first one. */ //: list(text)

	//Movement things.
	var/movement_cooldown = 1 as num // 1 is slower than normal human speed // Lower is faster.
	var/movement_sound = null as text|null			// If set, will play this sound when it moves on its own will.
	var/turn_sound = null as text|null				// If set, plays the sound when the mob's dir changes in most cases.
	var/movement_shake_radius = 0 as num		// If set, moving will shake the camera of all living mobs within this radius slightly.
	var/aquatic_movement = 0 as num			// If set, the mob will move through fluids with no hinderance.

	//Mob interaction
	var/response_help   = "tries to help" as text	// If clicked on help intent
	var/response_disarm = "tries to disarm" as text // If clicked on disarm intent
	var/response_harm   = "tries to hurt" as text	// If clicked on harm intent
	var/list/friends /* Mobs on this list wont get attacked regardless of faction status. Lazy. */ //: list(/mob/living)
	var/harm_intent_damage = 3 as num		// How much an unarmed harm click does to this mob.
	var/list/loot_list /* The list of lootable objects to drop, with "/path = prob%" structure. Interned per subtype in Initialize(). */ //: list(path = num)
	var/obj/item/card/id/myid// An ID card if they have one to give them access to stuff.
	var/organ_names = /datum/decl/mob_organ_names /* 'False' bodyparts that can be shown as hit by projectiles in place of the default humanoid bodyplan. */ //: path|null

	//Mob environment settings
	var/minbodytemp = 250 as num			// Minimum "okay" temperature in kelvin
	var/maxbodytemp = 350 as num			// Maximum of above
	var/heat_damage_per_tick = 3 as num	// Amount of damage applied if animal's body temperature is higher than maxbodytemp
	var/cold_damage_per_tick = 2 as num	// Same as heat_damage_per_tick, only if the bodytemperature it's lower than minbodytemp

	var/min_oxy = 5 as num					// Oxygen in moles, minimum, 0 is 'no minimum'
	var/max_oxy = 0 as num					// Oxygen in moles, maximum, 0 is 'no maximum'
	var/min_tox = 0 as num					// Phoron min
	var/max_tox = 1 as num					// Phoron max
	var/min_co2 = 0 as num					// CO2 min
	var/max_co2 = 5 as num					// CO2 max
	var/min_n2 = 0 as num					// N2 min
	var/max_n2 = 0 as num					// N2 max
	var/min_ch4 = 0 as num					// CH4 min
	var/max_ch4 = 5 as num					// CH4 max
	var/unsuitable_atoms_damage = 2 as num	// This damage is taken when atmos doesn't fit all the requirements above

	//Hostility settings
	var/taser_kill = 1 as num				// Is the mob weak to tasers

	//Attack ranged settings
	var/projectiletype /* The projectiles I shoot */ //: path|null
	var/projectilesound				/* The sound I make when I do it */ //: text|/sound|null
	var/projectile_accuracy = 0 as num		// Accuracy modifier to add onto the bullet when its fired.
	var/projectile_dispersion = 0 as num	// How many degrees to vary when I do it.
	var/casingtype /* What to make the hugely laggy casings pile out of */ //: path|null

	// Reloading settings, part of ranged code
	var/needs_reload = FALSE as num							// If TRUE, mob needs to reload occasionally
	var/reload_max = 1 as num									// How many shots the mob gets before it has to reload, will not be used if needs_reload is FALSE
	var/reload_count = 0 as num								// A counter to keep track of how many shots the mob has fired so far. Reloads when it hits reload_max.
	var/reload_time = 4 SECONDS as num							// How long it takes for a mob to reload. This is to buy a player a bit of time to run or fight.
	var/reload_sound = SFX_WEAPONS_FLIPBLADE as text	// What sound gets played when the mob successfully reloads. Defaults to the same sound as reloading guns. Can be null.

	//Mob melee settings
	var/melee_damage_lower = 2 as num		// Lower bound of randomized melee damage
	var/melee_damage_upper = 6 as num		// Upper bound of randomized melee damage
	var/list/attacktext //: list(text)
	var/list/friendly //: list(text)
	var/attack_sound = null as text|null				// Sound to play when I attack
	var/melee_miss_chance = 0 as num			// percent chance to miss a melee attack.
	var/attack_armor_pen = 0 as num			// How much armor pen this attack has.
	var/attack_injury_kind = INJURY_BLUNT as num	// What the melee attack inflicts (INJURY_*); armour is looked up by it.

	var/melee_attack_delay = 2 as num|null			// If set, the mob will do a windup animation and can miss if the target moves out of the way.
	var/ranged_attack_delay = null as num|null
	var/special_attack_delay = null as num|null
	COOLDOWN_DECLARE(ranged_cooldown)
	var/ranged_cooldown_time = 0 as num
	var/picked_color = FALSE as num
	var/picked_size = FALSE as num

	//Special attacks
//	var/special_attack_prob = 0				// The chance to ATTEMPT a special_attack_target(). If it fails, it will do a regular attack instead.
											// This is commented out to ease the AI attack logic by being (a bit more) determanistic.
											// You should instead limit special attacks using the below vars instead.
	var/special_attack_min_range = null as num|null		// The minimum distance required for an attempt to be made.
	var/special_attack_max_range = null as num|null		// The maximum for an attempt.
	var/special_attack_charges = null as num|null		// If set, special attacks will work off of a charge system, and won't be usable if all charges are expended. Good for grenades.
	var/special_attack_cooldown = null as num|null		// If set, special attacks will have a cooldown between uses.
	COOLDOWN_DECLARE(special_attack_cooldown_until)			// world.time when a special attack occured last, for cooldown calculations.

	//Damage resistances
	var/grab_resist = 0 as num				// Chance for a grab attempt to fail. Note that this is not a true resist and is just a prob() of failure.
	var/resistance = 0 as num				// Damage reduction for all types
	// Protection against heat/cold/electric/water effects.
	// 0 is no protection, 1 is total protection. Negative numbers increase vulnerability.
	var/heat_resist = 0.0 as num
	var/cold_resist = 0.0 as num
	var/shock_resist = 0.0 as num
	var/water_resist = 1.0 as num
	var/poison_resist = 0.0 as num
	var/thick_armor = FALSE as num // Stops injections and "injections".
	var/supernatural = FALSE as num		// Ditto.

	// don't process me if there's nobody around to see it
	low_priority = TRUE
	// Used for if the mob can drop limbs. Overrides species dmi.
	// Used for if the mob can drop limbs. Overrides the icon cache key, so it doesn't keep remaking the icon needlessly.
	var/understands_common = TRUE as num // Makes it so that simplemobs can understand galcomm without being able to speak it.
	var/heal_countdown = 5 as num // A cooldown ticker for passive healing
	var/list/myid_access /* Lazy per-subtype constant. */ //: list(num)
	var/ID_provided = FALSE as num
	// Move/Shoot/Attack delays based on damage
	var/damage_fatigue_mult = 1 as num			// Our multiplier for how heavily mobs are affected by injury. [UPDATE THIS IF THE FORMULA CHANGES]: Formula = injury_level = round(rand(1,3) * damage_fatigue_mult * clamp(((rand(2,5) * vitality()) - rand(0,2)), 1, 5))
	var/injury_level = 0 as num 				// What our injury level is. Rather than being the flat damage, this is the amount added to various delays to simulate injuries in a manner as lightweight as possible.
	var/threshold = 0.6 as num					// When we start slowing down. Configure this setting per-mob. Default is 60%
	var/injury_enrages = FALSE as num			// Do injuries enrage (aka strengthen) our mob? If yes, we'll interpret how hurt we are differently.

	var/has_recoloured = FALSE as num
	COOLDOWN_DECLARE(hunting_cooldown)
	var/hasthermals = TRUE as num
	var/isthermal = 0 as num

	//vars for vore_icons toggle control
	var/vore_icons_cache = null as num|null // null by default. Going from ON to OFF should store vore_icons val here, OFF to ON reset as null

	var/obj/movement_target //Used by some mobs to hunt down food. Mainly noodle and Ian.


CAPABILITIES(/mob/living/simple_mob)
	per_type(nameof(friendly), PROC_REF(build_friendly), copy_on_write = TRUE)
	per_type(nameof(attacktext), PROC_REF(build_attacktext), copy_on_write = TRUE)
	configure(atom_rules(armor_spec = "bio=100;rad=100"))
	// Another player's toggles on an animal beside them, in the Inspect tab's actions (vore/eating/simple_animal.dm).
	op("toggle_animal_digestion", menu(inspect_only = TRUE, desc = "Enables digestion on this mob for 20 minutes."), label("Toggle Animal's Digestion"), when_proc(PROC_REF(vore_toggles_offered)), when(req_actor_kind(/mob/living/carbon/human)), needs(req_adjacent(), req_capable(), req(PROC_REF(vore_toggle_belly_ready))), then(PROC_REF(toggle_digestion_op)))
	op("toggle_animal_gurgle", menu(inspect_only = TRUE, desc = "Switches between Fancy and Classic sounds on this mob."), label("Toggle Animal's Gurgle Sounds"), when_proc(PROC_REF(vore_toggles_offered)), when(req_actor_kind(/mob/living)), needs(req_adjacent(), req_capable(), req(PROC_REF(vore_toggle_belly_ready))), then(PROC_REF(toggle_fancygurgle_op)))
	op("toggle_vore_icons", menu(button = "Toggle Vore Sprite", desc = "Toggle visibility of changed mob sprite when you have eaten other things.", category = ABILITY_CATEGORY_GENERAL), label("Toggle Vore Sprite"), needs(req_self()), then(PROC_REF(toggle_vore_icons_op)))
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(simple_mob_blast))))
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_by)))
	configure(living_rules(vore_capacity = 1, use_modern_ai = TRUE, has_huds = TRUE))
	configure(footstep_rules(footstep_type = FOOTSTEP_MOB_SHOE, footstep_volume = 1, footstep_e_range = -6))
	configure(movable_motion(does_spin = FALSE, blocks_emissive = EMISSIVE_BLOCK_UNIQUE)) // no stripping of simplemobs; note, this should be refactored to drop priority overlays
	configure(mob_nature(gib_on_butchery = TRUE, drops_organs = FALSE))
	ref_one(nameof(movement_target), /obj)
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("digest_leave_remains" = TRUE, "strip_pref" = FALSE, "can_be_drop_pred" = TRUE, "can_be_drop_prey" = TRUE))
	configure(mob_kind(death_message = "dies!", attack_icon = 'icons/effects/effects.dmi', attack_icon_state = "slash", attack_cooldown = 10))
	configure(mob_movement(bump = HEAVY, swap = ~HEAVY, push = ~HEAVY))
	ref_many(nameof(prey_excludes))
	op("reload", ai(), wait(PROC_REF(reload_wait)), then(PROC_REF(reload_done)))
	mob_attacks()
	ref_many(nameof(tamers))
	owns_one(nameof(myid), /obj/item/card/id, starts = PROC_REF(start_id))
	// per-subtype constant tables: every instance of a type shares one list (a subtype that changes its attacktext copies it first)
	per_type(nameof(attacktext), TYPE_PROC_REF(/datum, per_type_own))
	per_type(nameof(friendly), TYPE_PROC_REF(/datum, per_type_own))
	per_type(nameof(loot_list), TYPE_PROC_REF(/datum, per_type_own))
	per_type(nameof(myid_access), TYPE_PROC_REF(/datum, per_type_own))
	per_type(nameof(organ_names), PROC_REF(organ_names_decl))
	knows(nameof(has_langs), default = TRUE)
	// a mob with no living state of its own wears its type's icon state (it would turn invisible otherwise)
	derives(nameof(icon_living), PROC_REF(default_icon_living))
	verb_entry(/mob/living/simple_mob/proc/ColorMate, when = cond_config(/datum/config_entry/flag/allow_simple_mob_recolor))
	footstep()
	owns_one(nameof(mob_radio), /obj/item/radio/headset)
	on_notice(/datum/notice/hit/emp, then(PROC_REF(synthetic_emp_surge)))
	on_notice(/datum/notice/hit, then(PROC_REF(thrown_reaction_sound)))
	verb_entry(/mob/verb/observe, hidden = TRUE)
	verb_entry(/mob/living/simple_mob/proc/animal_nom, when = nameof(vore_active)) // useable before the vorgans initialise
	verb_entry(/mob/living/proc/shred_limb, when = nameof(vore_active))
	op("nutrition_heal", menu(button = "Nutrition Heal"), needs(req(PROC_REF(hungry_enough_to_heal))),
		asks(/datum/prompt/number/animal_nutrition_heal, fields = list("question" = computed(PROC_REF(nutrition_heal_question))), ends_on_no = TRUE, step = "amount"),
		wait(PROC_REF(nutrition_heal_time)), then(PROC_REF(nutrition_heal_done)))
	verb_entry(/mob/living/simple_mob/proc/use_headset) // TGPanel
	verb_entry(/mob/living/simple_mob/proc/use_pda) // TGPanel
	verb_entry(/mob/living/simple_mob/proc/pick_size, login = TRUE)
	verb_entry(/mob/living/simple_mob/proc/pick_color, login = TRUE)
	verb_entry(/mob/living/simple_mob/proc/set_name, login = TRUE)
	verb_entry(/mob/living/simple_mob/proc/set_desc, login = TRUE)
	verb_entry(/mob/living/simple_mob/proc/choose_gender, login = TRUE)
	// a ghost becomes a ghost-joinable mob after a yes (the old attack_ghost; a mob nobody may join is not offered)
	op("ghost_join", observer(), label("Inhabit"), when(nameof(ghostjoin)), needs(req(PROC_REF(can_ghost_join))),
		asks(/datum/prompt/yes_no, fields = list("title" = "Become Mob", "question" = computed(PROC_REF(ghost_join_question)), "timeout" = 20 SECONDS), keeps = TARGET_PRESENT),
		then(PROC_REF(reply_ghost_join)))
	ref_many(nameof(friends))

// Verbs every simple mob has, or doesn't, by what it is (code/engine/grant_verbs.dm).

/// Its ID card, when its type gives it one (owns_one(starts =)), with the type's access.
/mob/living/simple_mob/proc/start_id(current /*: /datum|path|null */, mapload as num) as /obj/item/card/id
	if(!ID_provided)
		return null
	var/obj/item/card/id/card = new /obj/item/card/id(src)
	card.set_access(id_access())
	return card

/// The access its ID card starts with: the type's myid_access (a subtype may add to it).
/mob/living/simple_mob/proc/id_access() as /list /*returns: list(num)*/
	return myid_access ? myid_access.Copy() : list()

/// Its organ names' shared decl (per_type()).
/mob/living/simple_mob/proc/organ_names_decl(var_name as text) as /datum/decl
	return organ_names ? GET_DECL(organ_names) : null

/// Its living state, or its type's icon state when it has none (derives(), once at init, after the rolls).
/mob/living/simple_mob/proc/default_icon_living() as text
	return icon_living || initial(icon_state)

// eye glow comes off and belly contents are released.
/mob/living/simple_mob/on_destroy(force as num)
	release_vore_contents()
	..()

//Client attached

/mob/living/simple_mob/Login()
	. = ..()
	to_chat(src,span_boldnotice("You are \the [src].") + " [player_msg]")
	if(vore_active && !voremob_loaded)
		init_vore(TRUE)
	if(hasthermals)
		grant(src, granted_verb(/mob/living/simple_mob/proc/hunting_vision), src) //So that maint preds can see prey through walls, to make it easier to find them.

/mob/living/simple_mob/proc/pick_size() as null
	set name = "Pick Size"

	if(picked_size)
		to_chat(src, span_notice("You have already picked a size! If you picked the wrong size, ask an admin to change your picked_size variable to 0."))
		return
	if(!pref_allowed(src, src, PREF_RESIZE))
		to_chat(src, span_warning("You are immune to resizing!"))
		return

	var/nagmessage = "Pick a size between [RESIZE_MINIMUM * 100] to [RESIZE_MAXIMUM * 100]%. (Only usable once!)"
	open_request(src, /datum/prompt/number, PROC_REF(size_picked), answerer = src, title = "Pick a Size", question = nagmessage, default = size_multiplier*100, max_value = RESIZE_MAXIMUM * 100, min_value = RESIZE_MINIMUM * 100, timeout = 0)

/mob/living/simple_mob/proc/size_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	var/new_size = A.answer.value
	if(!picked_size && size_range_check(new_size))
		resize(new_size/100, uncapped = has_large_resize_bounds(), ignore_prefs = TRUE)
		set_picked_size(TRUE)

/mob/living/simple_mob/proc/pick_color() as null
	set name = "Pick Color"
	set desc = "You can set your color!"
	if(picked_color)
		to_chat(src, span_notice("You have already picked a color! If you picked the wrong color, ask an admin to change your picked_color variable to 0."))
		return
	open_request(src, /datum/prompt/color, PROC_REF(color_picked), answerer = usr, question = "Choose a color.", default = color, timeout = 0)

/mob/living/simple_mob/proc/color_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	if(!picked_color)
		set_color(A.answer.value)
	set_picked_color(TRUE)

/mob/living/simple_mob/SelfMove(turf/n, direct as num, movetime as num)
	var/turf/old_turf = get_turf(src)
	var/old_dir = dir
	. = ..()
	if(. && movement_shake_radius)
		for(var/mob/living/L in exterior_range(movement_shake_radius, src))
			shake_camera(L, 1, 1)
	if(turn_sound && dir != old_dir)
		playsound(src, turn_sound, 50, 1)
	else if(movement_sound && old_turf != get_turf(src)) // Playing both sounds at the same time generally sounds bad.
		playsound(src, movement_sound, 50, 1)
/*
/mob/living/simple_mob/set_dir(new_dir)
	if(dir != new_dir)
		playsound(src, turn_sound, 50, 1)
	return ..()
*/
/mob/living/simple_mob/movement_delay()
	. = movement_cooldown

	if(living_rules_of(src).force_max_speed)
		return -3

	if(src.haste)
		return -3
	. += src.slowdown
	var/penalty_scale = src.penalty_scale
	if(penalty_scale != 1 && . > movement_cooldown)
		. = movement_cooldown + (. - movement_cooldown) * penalty_scale

	// Turf related slowdown
	var/turf/T = get_turf(src)
	if(T && T.movement_cost && !(get_hovering(src) || src.flying || is_incorporeal())) // Flying mobs ignore turf-based slowdown. Aquatic mobs ignore water slowdown, and can gain bonus speed in it.
		if(istype(T,/turf/simulated/floor/water) && aquatic_movement)
			. -= aquatic_movement - 1
		else
			. += T.movement_cost
		if(src.flying)
			adjust_nutrition(-0.5)

	if(purge)//Purged creatures will move more slowly. The more time before their purge stops, the slower they'll move.
		if(. <= 0)
			. = 1
		. *= purge

	if(m_intent == I_WALK)
		. *= 1.5

	if(injury_enrages) // If we enrage, then do this, else
		. -= injury_level
	else
		. += injury_level
	// Stop

	. += CONFIG_GET(number/animal_delay)

	. += ..()

/mob/living/simple_mob/get_status_tab_items()
	. = ..()
	. += ""
	. += "Health: [round(vitality() * 100)]%"

/mob/living/simple_mob/proc/chase_target(ticker as num) as null
	if(QDELETED(movement_target))
		rel_clear(src, nameof(movement_target))
		return

	if(ticker < 10 && (exterior_dist(src, movement_target) > 1)) //We only chase our target for 10 tiles or until we are next to them.
		step_to(src,movement_target,1)
		after(src, 0.3 SECONDS, PROC_REF(chase_target), with = list(++ticker))
		return

	face_atom(movement_target)

	if(isturf(movement_target.loc))
		UnarmedAttack(movement_target, TRUE, I_HELP)
	else if(ishuman(movement_target.loc) && prob(20))
		visible_emote("stares at the [movement_target] that [movement_target.loc] has with an unknowable gaze.")
	rel_clear(src, nameof(movement_target))

/mob/living/simple_mob/say_quote(message as text, datum/language/speaking = null)
	if(speak_emote.len)
		. = pick(speak_emote)
	else if(speaking)
		. = ..()

/mob/living/simple_mob/get_speech_ending(verb as text, ending)
	return verb

/mob/living/simple_mob/is_sentient()
	return kind_of(src).mob_class & (MOB_CLASS_HUMANOID|MOB_CLASS_ANIMAL|MOB_CLASS_SLIME) // Update this if needed.

/mob/living/simple_mob/get_nametag_desc(mob/user)
	return span_italics("[tt_desc]")

/mob/living/simple_mob/make_hud_overlays()
	rel_add(src, nameof(hud_list), gen_hud_image(GLOB.buildmode_hud, src, "ai_0", plane = PLANE_BUILDMODE), STATUS_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image(GLOB.buildmode_hud, src, "ais_1", plane = PLANE_BUILDMODE), LIFE_HUD)

//Makes it so that simplemobs can understand galcomm without being able to speak it.
/mob/living/simple_mob/say_understands(mob/other, datum/language/speaking = null)
	if(understands_common && (speaking?.name == LANGUAGE_GALCOM || !speaking))
		return TRUE
	return ..()

/datum/decl/mob_organ_names
//When in doubt, it's probably got a body.
TYPE_TABLE_DECLARE(/datum/decl/mob_organ_names, mob_organ_hit_zones, list("body"))

/*
 * How injured are we? Returns a number that is then added to movement cooldown and firing/melee delay respectively.
 * Called by movement_delay and our firing/melee delay checks
*/
/mob/living/simple_mob/proc/get_injury_level(mob/living/simple_mob/M) as null
	var/h = vitality() // 0..1 wellness left (pain-free: simple bodies don't feel pain)
	if(h > 0) 												// Safety: nothing to compute for a dead/zeroed body
		if(h <= threshold) 									// Did our health go below our threshold %?
			var/totaldelay = round(rand(1,3) * damage_fatigue_mult * clamp(((rand(2,5) * h) - rand(0,2)), 1, 5)) 	// totaldelay is how much delay we're going to feed into attacks and movement. Do NOT change this formula unless you know how to math.
			injury_level = totaldelay 						// Adds our returned slowdown to the mob's injury level
		else												// Healed back over our threshold percentage: reset
			injury_level = 0								// Reset to no slowdown

/mob/living/simple_mob/proc/ColorMate() as null
	set name = "Recolour"
	set desc = "Allows to recolour once."

	if(has_recoloured)
		to_chat(src, "You've already recoloured yourself once. You are only allowed to recolour yourself once during a around.")
		return

	// The window paints us in place (and sets has_recoloured); there's no answer to act on.
	open_request(src, /datum/prompt/colormatrix, null, answerer = src, title = "Animal Recolor", question = "Allows you to recolor yourself", preview = src, ui_state = GLOB.tgui_conscious_state)

//Thermal vision adding

/mob/living/simple_mob/proc/hunting_vision() as null
	set name = "Track Prey Through Walls"
	set desc = "Uses you natural predatory instincts to seek out prey even through walls, or your natural survival instincts to spot predators from a distance."

	if(COOLDOWN_FINISHED(src, hunting_cooldown))
		to_chat(src, "You can sense other creatures by focusing carefully on your surroundings.")
		sight |= SEE_MOBS
		COOLDOWN_START(src, hunting_cooldown, 5 MINUTES)
		after(src, 1 MINUTE, PROC_REF(hunting_vision_ends))
	else if(COOLDOWN_TIMELEFT(src, hunting_cooldown))
		to_chat(src, "You must wait for a while before using this again.")

/mob/living/simple_mob/proc/character_directory_species() as text
	return "simplemob"

/mob/living/simple_mob/proc/toggle_vore_icons() as null
	if(!vore_icons && !vore_icons_cache)
		to_chat(src,span_warning("This simplemob has no vore sprite."))
	else if(isnull(vore_icons_cache))
		vore_icons_cache = vore_icons
		set_vore_icons(0)
		to_chat(src,span_warning("Vore sprite disabled."))
	else
		set_vore_icons(vore_icons_cache)
		vore_icons_cache = null
		to_chat(src,span_warning("Vore sprite enabled."))

/mob/living/simple_mob/proc/toggle_vore_icons_op(datum/act/op/A) as null
	toggle_vore_icons()

/// Simple mob slip logic, should be overriden if you want the simple mob to slip under certain conditions
/mob/living/simple_mob/proc/animal_slip(wet_level as num, dirtslip as num) as num
	return FALSE

// === merged from simple_mob_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/mob/living/simple_mob
	melee_attack_delay = 1
	melee_miss_chance = 25

	var/temperature_range = 40 as num			// How close will they get to environmental temperature before their body stops changing its heat

	var/vore_active = 0 as num					// If vore behavior is enabled for this mob

	var/vore_max_size = RESIZE_HUGE as num		// The max size this mob will consider eating
	var/vore_min_size = RESIZE_TINY as num 	// The min size this mob will consider eating
	var/vore_bump_chance = 0 as num // Chance of trying to eat anyone that bumps into them, regardless of hostility
	var/vore_bump_emote	= "grabs hold of" as text				// Allow messages for bumpnom mobs to have a flavorful bumpnom
	var/vore_pounce_chance = 5 as num			// Chance of this mob knocking down an opponent
	COOLDOWN_DECLARE(vore_pounce_cooldown) // Cooldown timer - if it fails a pounce it won't pounce again for a while
	var/vore_pounce_successrate	= 100 as num	// Chance of a pounce succeeding against a theoretical 0-health opponent
	var/vore_pounce_falloff = 1 as num			// Success rate falloff per %health of target mob.
	var/vore_pounce_maxhealth = 80 as num		// Mob will not attempt to pounce targets above this %health
	var/vore_standing_too = 0 as num			// Can also eat non-stunned mobs
	var/vore_ignores_undigestable = FALSE as num	// If set to true, will refuse to eat mobs who are undigestable by the prefs toggle.
	var/swallowsound = null as text|null				// What noise plays when you succeed in eating the mob.

	var/vore_default_mode = DM_DIGEST as text	// Default bellymode (DM_DIGEST, DM_HOLD, DM_ABSORB)
	var/vore_default_flags = 0 as num			// No flags
	var/vore_digest_chance = 25 as num			// Chance to switch to digest mode if resisted
	var/vore_absorb_chance = 0 as num			// Chance to switch to absorb mode if resisted
	var/vore_escape_chance = 25 as num			// Chance of resisting out of mob
	var/vore_escape_chance_absorbed = 20 as num// Chance of absorbed prey finishing an escape. Requires a successful escape roll against the above as well.

	var/vore_stomach_name as text|null				// The name for the first belly if not "stomach"
	var/vore_stomach_flavor as text|null				// The flavortext for the first belly if not the default

	var/vore_default_item_mode = IM_DIGEST_FOOD as text			//How belly will interact with items
	var/vore_default_contaminates = TRUE as num // Will it contaminate? // Put back to true like it always was.
	var/vore_default_contamination_flavor = "Generic" as text	//Contamination descriptors
	var/vore_default_contamination_color = "green" as text		//Contamination color


	var/vore_attack_override = FALSE as num	// Enable on mobs you want to have special behaviour on melee grab attack.

	var/mount_offset_x = 5 as num				// Horizontal riding offset.
	var/mount_offset_y = 8 as num				// Vertical riding offset

	var/obj/item/radio/headset/mob_radio		//Adminbus headset for simplemob shenanigans.
	var/damage_threshold  = 0 as num //For some mobs, they have a damage threshold required to deal damage to them.

	var/nom_mob = FALSE as num //If a mob is meant to be hostile for vore purposes but is otherwise not hostile, if true makes certain AI ignore the mob

	var/voremob_loaded = FALSE as num // On-demand belly loading.

//For all those ID-having mobs
/mob/living/simple_mob/GetIdCard()
	if(get_active_hand())
		var/obj/item/I = get_active_hand()
		var/id = I.GetID()
		if(id)
			return id
	if(myid)
		return myid

/mob/living/simple_mob/proc/will_eat(mob/living/M) as num
	if(client) //You do this yourself, dick!
		// ai_log("vr/wont eat [M] because we're player-controlled", 3) // AI TEMPORARY REMOVAL
		return 0
	if(!istype(M)) //Can't eat 'em if they ain't /mob/living
		// ai_log("vr/wont eat [M] because they are not /mob/living", 3) // AI TEMPORARY REMOVAL
		return 0
	if(src == M) //Don't eat YOURSELF dork
		// ai_log("vr/won't eat [M] because it's me!", 3) // AI TEMPORARY REMOVAL
		return 0
	if(M.is_incorporeal()) // No eating the phased ones
		return 0
	if(vore_ignores_undigestable && !pref_allowed(M, src, PREF_DIGEST, PREF_ROLE_PREY)) //Don't eat people with nogurgle prefs
		// ai_log("vr/wont eat [M] because I am picky", 3) // AI TEMPORARY REMOVAL
		return 0
	if(!pref_allowed(M, src, PREF_MOB_VORE, PREF_ROLE_PREY) || !pref_allowed(M, src, PREF_DEVOUR, PREF_ROLE_PREY)) // Don't eat people who don't want to be ate by mobs
		// ai_log("vr/wont eat [M] because they don't allow mob vore", 3) // AI TEMPORARY REMOVAL
		return 0
	if(LAZYFIND(prey_excludes, M)) // They're excluded
		// ai_log("vr/wont eat [M] because they are excluded", 3) // AI TEMPORARY REMOVAL
		return 0
	var/prey_size = M.get_effective_size(TRUE)
	if(prey_size < vore_min_size || prey_size > vore_max_size)
		// ai_log("vr/wont eat [M] because they too small or too big", 3) // AI TEMPORARY REMOVAL
		return 0
	if(living_rules_of(src).vore_capacity != 0 && (vore_fullness >= living_rules_of(src).vore_capacity)) // We're too full to fit them
		// ai_log("vr/wont eat [M] because I am too full", 3) // AI TEMPORARY REMOVAL
		return 0
	return 1

/mob/living/simple_mob/apply_attack(atom/A, damage_to_do as num, stance = I_HURT as text)
	if(isliving(A)) // Converts target to living
		var/mob/living/L = A

		//ai_log("vr/do_attack() [L]", 3)
		// If we're not hungry, call the sideways "parent" to do normal punching
		if(!vore_active)
			return ..()

		// If target is standing we might pounce and knock them down instead of attacking
		var/pouncechance = CanPounceTarget(L)
		if(pouncechance)
			return PounceTarget(L, pouncechance)

		// We're not attempting a pounce, if they're down or we can eat standing, do it as long as they're edible. Otherwise, hit normally.
		if(will_eat(L) && (L.lying || vore_standing_too))
			return EatTarget(L)
		else
			return ..()
	else
		return ..()

/mob/living/simple_mob/proc/CanPounceTarget(mob/living/M) as num //returns either FALSE or a %chance of success
	if(!M.canmove || issilicon(M) || !COOLDOWN_FINISHED(src, vore_pounce_cooldown)) //eliminate situations where pouncing CANNOT happen
		return FALSE
	if(M.is_incorporeal())
		return FALSE
	if(!prob(vore_pounce_chance) || !will_eat(M)) //mob doesn't want to pounce
		return FALSE
	if(vore_standing_too) //100% chance of hitting people we can eat on the spot
		return 100
	var/TargetHealthPercent = M.vitality() * 100 //now we start looking at the target itself
	if (TargetHealthPercent > vore_pounce_maxhealth) //target is too healthy to pounce
		return FALSE
	else
		return max(0,(vore_pounce_successrate - (vore_pounce_falloff * TargetHealthPercent)))

/mob/living/simple_mob/proc/PounceTarget(mob/living/M, successrate = 100 as num) as /mob/living
	COOLDOWN_START(src, vore_pounce_cooldown, 20 SECONDS) // don't attempt another pounce for a while
	if(prob(successrate)) // pounce success!
		M.status_at_least(STAT_WEAKENED, 5)
		M.status_adjust(STAT_STUNNED, 2)
		act_message(src, M, null, MSG_OTHERS(span_danger("%U% pounces on %T%!")))
	else // pounce misses!
		act_message(src, M, null, MSG_OTHERS(span_danger("%U% attempts to pounce %T% but misses!")))
		play_sfx(src, SFX_WEAPONS_PUNCHMISS)

	if(will_eat(M) && (M.lying || vore_standing_too)) //if they're edible then eat them too
		return EatTarget(M)
	else
		return //just leave them

// Attempt to eat target
// TODO - Review this.  Could be some issues here
/mob/living/simple_mob/proc/EatTarget(mob/living/M) as /mob/living
	// ai_log("vr/EatTarget() [M]",2) // AI TEMPORARY REMOVAL
	// stop_automated_movement = 1 // AI TEMPORARY REMOVAL
	var/old_target = M
	ai_busy_begin() // AI TEMPORARY EDIT
	. = animal_nom(M)
	playsound(src, swallowsound, 50, 1)

	if(.)
		// If we succesfully ate them, lose the target
		ai_busy_end() // lose_target(M) //Unsure what to put here. Replaced with set_AI_busy(1) // AI TEMPORARY EDIT
		return old_target
	else if(old_target == M)
		// If we didn't but they are still our target, go back to attack.
		// but don't run the handler immediately, wait until next tick
		// Otherwise we'll be in a possibly infinate loop
		ai_busy_end() // AI TEMPORARY EDIT
	// stop_automated_movement = 0 // AI TEMPORARY EDIT

// Make sure you don't call ..() on this one, otherwise you duplicate work.
/mob/living/simple_mob/init_vore(force as num)
	if(force)
		set_vore_active(TRUE)
		set_voremob_loaded(TRUE)
	if(!vore_active || nature_of(src).no_vore || !voremob_loaded)
		return

	enable_slosh() // Sloshy element

	if(!soulgem)
		rel_set(src, nameof(soulgem), new /obj/soulgem(src))

	// Its digestion and gurgle toggles are ops offered once the bellies are loaded (vore_toggles_offered()).
	grant(src, granted_verb(/mob/living/proc/vertical_nom), src)
	grant(src, granted_verb(/mob/living/simple_mob/proc/animal_nom), src)
	grant(src, granted_verb(/mob/living/proc/shred_limb), src)
	grant(src, granted_verb(/mob/living/proc/eat_trash), src)
	grant(src, granted_verb(/mob/living/proc/toggle_trash_catching), src)

	if(LAZYLEN(vore_organs))
		return

	pref_set(src, PREF_SPONT_PRED, PREF_YES) // Mobs will eat anyone that decides to drop/slip into them by default.
	load_default_bellies()

/mob/living/simple_mob/proc/load_default_bellies() as null
	//A much more detailed version of the default /living implementation
	var/obj/belly/B = new /obj/belly(src)
	set_vore_selected(src, B)
	B.immutable = 1
	B.set_affects_vore_sprites(TRUE)
	B.name = vore_stomach_name ? vore_stomach_name : "stomach"
	B.desc = vore_stomach_flavor ? vore_stomach_flavor : "Your surroundings are warm, soft, and slimy. Makes sense, considering you're inside \the [name]."
	B.set_digest_mode(vore_default_mode)
	B.set_mode_flags(vore_default_flags)
	B.set_item_digest_mode(vore_default_item_mode)
	B.set_contaminates(vore_default_contaminates)
	B.set_contamination_flavor(vore_default_contamination_flavor)
	B.set_contamination_color(vore_default_contamination_color)
	B.set_escapable(vore_escape_chance > 0 ? B_ESCAPABLE_DEFAULT : B_ESCAPABLE_NONE)
	B.set_escapechance(vore_escape_chance)
	B.set_escapechance_absorbed(vore_escape_chance_absorbed)
	B.set_digestchance(vore_digest_chance)
	B.set_absorbchance(vore_absorb_chance)
	B.human_prey_swallow_time = swallowTime
	B.nonhuman_prey_swallow_time = swallowTime
	B.set_vore_verb("swallow")
	B.own_emote_lists()
	B.set_emote_lists_at(DM_HOLD, list( // We need more that aren't repetitive. I suck at endo. -Ace
		"The insides knead at you gently for a moment.",
		"The guts glorp wetly around you as some air shifts.",
		"The predator takes a deep breath and sighs, shifting you somewhat.",
		"The stomach squeezes you tight for a moment, then relaxes harmlessly.",
		"The predator's calm breathing and thumping heartbeat pulses around you.",
		"The warm walls kneads harmlessly against you.",
		"The liquids churn around you, though there doesn't seem to be much effect.",
		"The sound of bodily movements drown out everything for a moment.",
		"The predator's movements gently force you into a different position."))
	B.own_emote_lists()
	B.set_emote_lists_at(DM_DIGEST, list(
		"The burning acids eat away at your form.",
		"The muscular stomach flesh grinds harshly against you.",
		"The caustic air stings your chest when you try to breathe.",
		"The slimy guts squeeze inward to help the digestive juices soften you up.",
		"The onslaught against your body doesn't seem to be letting up; you're food now.",
		"The predator's body ripples and crushes against you as digestive enzymes pull you apart.",
		"The juices pooling beneath you sizzle against your sore skin.",
		"The churning walls slowly pulverize you into meaty nutrients.",
		"The stomach glorps and gurgles as it tries to work you into slop."))
	pref_set(src, PREF_SPONT_PRED, PREF_YES) // Mobs will eat anyone that decides to drop/slip into them by default.
	B.set_belly_fullscreen("a_tumby")
	B.set_belly_fullscreen_color("#823232")
	B.set_belly_fullscreen_color2("#823232")

/// Something walked into it (the bump action's notice): it may try to eat the bumper.
/mob/living/simple_mob/proc/bumped_by(datum/notice/bumped/A) as null
	var/datum/notice/bumped/N = A
	tryBumpNom(N.bumper)

/mob/living/simple_mob/proc/tryBumpNom(mob/tmob) as num
	//returns TRUE if we actually start an attempt to bumpnom, FALSE if checks fail or the random bump nom chance fails
	if(istype(tmob) && will_eat(tmob) && !istype(tmob, type) && prob(vore_bump_chance) && !ckey) //check if they decide to eat. Includes sanity check to prevent cannibalism.
		if(!nature_of(src).faction_bump_vore && mob_rules_of(src).faction == mob_rules_of(tmob).faction)
			return FALSE
		if(tmob.canmove && prob(vore_pounce_chance)) //if they'd pounce for other noms, pounce for these too, otherwise still try and eat them if they hold still
			tmob.status_at_least(STAT_WEAKENED, 5)
		act_message(src, tmob, null, MSG_OTHERS(span_danger("%U% [vore_bump_emote] %T%!")), chat_type = MESSAGE_TYPE_VORE)
		// The swallow wait is the devour op's (vore_procs.dm attempt_to_devour_prey): animal_nom() returns once it has started, and the
		// brain stays busy while the op waits (waits_on_op()).
		animal_nom(tmob)
		return TRUE
	return FALSE

// Checks to see if mob doesn't like this kind of turf
/mob/living/simple_mob/IMove(turf/newloc, safety = TRUE as num)
	if(istype(newloc,/turf/open/fixed/floor/sky))
		return MOVEMENT_FAILED //Mobs aren't that stupid, probably
	return ..() // Procede as normal.

// Riding
/datum/riding/simple_mob
	keytype = /obj/item/material/twohanded/riding_crop // Crack!
	nonhuman_key_exemption = FALSE	// If true, nonhumans who can't hold keys don't need them, like borgs and simplemobs.
	key_name = "a riding crop"		// What the 'keys' for the thing being rided on would be called.
	only_one_driver = TRUE			// If true, only the person in 'front' (first on list of riding mobs) can drive.

/datum/riding/simple_mob/handle_vehicle_layer()
	ridden().restore_initial_layer()

/datum/riding/simple_mob/ride_check(mob/living/M)
	var/mob/living/L = ridden()
	if(L.stat)
		force_dismount(M)
		return FALSE
	return TRUE

/datum/riding/simple_mob/force_dismount(mob/M)
	. =..()
	ridden().visible_message(span_notice("[M] stops riding [ridden()]!"))

/datum/riding/simple_mob/get_offsets(pass_index as num) // list(dir = x, y, layer)
	var/mob/living/simple_mob/L = ridden()
	var/scale = L.size_multiplier
	var/scale_difference = (L.size_multiplier - rider_size) * 10

	var/list/values /*: list(text = list(num)) */ = list(
		"[NORTH]" = list(0, L.mount_offset_y*scale + scale_difference, ABOVE_MOB_LAYER),
		"[SOUTH]" = list(0, L.mount_offset_y*scale + scale_difference, BELOW_MOB_LAYER),
		"[EAST]" = list(-L.mount_offset_x*scale, L.mount_offset_y*scale + scale_difference, ABOVE_MOB_LAYER),
		"[WEST]" = list(L.mount_offset_x*scale, L.mount_offset_y*scale + scale_difference, ABOVE_MOB_LAYER))

	return values

/mob/living/simple_mob/buckle_mob(mob/living/M, authority /*: num|/datum/authority_grant */ = null, check_loc = TRUE as num)
	if(authority_skips(authority, SKIP_REQUIREMENTS))
		return ..() // Skip our checks
	if(!riding_datum)
		return FALSE
	if(lying)
		return FALSE
	if(!ishuman(M))
		return FALSE
	if(M in src?.buckled_mob_list())
		return FALSE
	if(M.get_effective_size(FALSE) > get_effective_size(FALSE) * 1.2)
		to_chat(src,span_warning("This isn't a pony show! You need to be bigger for them to ride."))
		return FALSE

	var/mob/living/carbon/human/H = M

	if(H.loc != src.loc)
		if(H.Adjacent(src))
			H.forceMove(get_turf(src))

	. = ..()
	if(.)
		riding_datum.rider_size = H.size_multiplier
		src?.buckled_mob_list()[H] = "riding"

/mob/living/simple_mob/unarmed_touch(mob/living/user, stance = I_HELP as text)
	if(riding_datum && LAZYLEN(src?.buckled_mob_list()))
		//We're getting off!
		if(user in src?.buckled_mob_list())
			riding_datum.force_dismount(user)
		//We're kicking everyone off!
		if(user == src)
			for(var/rider in src?.buckled_mob_list())
				riding_datum.force_dismount(rider)
	else
		. = ..()

/mob/living/simple_mob/proc/animal_mount(mob/living/M) as null
	set name = "Animal Mount/Dismount"
	set desc = "Let people ride on you."

	if(LAZYLEN(src?.buckled_mob_list()))
		for(var/rider in src?.buckled_mob_list())
			riding_datum.force_dismount(rider)
		return
	if (stat != CONSCIOUS)
		return
	if(!can_buckle || !istype(M) || !M.Adjacent(src) || M?.buckled_to())
		return
	if(buckle_mob(M))
		visible_message(span_notice("[M] starts riding [name]!"))

/mob/living/simple_mob/handle_message_mode(message_mode as text, message as text, verb as text, used_radios /*: list(/obj/item/radio) */, speaking /*: /datum/language|list(/obj/item/radio) */, alt_name)
	if(message_mode)
		if(message_mode == "intercom")
			for(var/obj/item/radio/intercom/I in exterior_seen(1, null))
				I.talk_into(src,message,message_mode,verb,speaking)
				used_radios += I
		if(message_mode == "headset")
			if(mob_radio && istype(mob_radio,/obj/item/radio/headset))
				mob_radio.talk_into(src,message,message_mode,verb,speaking)
				used_radios += mob_radio
		else
			if(mob_radio && istype(mob_radio,/obj/item/radio/headset))
				if(mob_radio.channels[message_mode])
					mob_radio.talk_into(src,message,message_mode,verb,speaking)
					used_radios += mob_radio
	else
		..()

/mob/living/simple_mob/proc/leap() as null
	set name = "Pounce Target"
	set desc = "Select a target to pounce at."

	if(!COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		to_chat(src, "Your legs need some more rest.")
		return

	if(incapacitated(INCAPACITATION_DISABLED))
		to_chat(src, "You cannot leap in your current state.")
		return

	var/list/choices /*: list(/mob/living) */ = list()
	for(var/mob/living/M in exterior_seen(3,src))
		choices += M
	choices -= src

	open_request(src, /datum/prompt/choice, PROC_REF(leap_target_chosen), answerer = src, title = "Target Choice", question = "Who do you wish to leap at?", choices = choices, ask_flags = ASK_CONSCIOUS, timeout = 0)

/mob/living/simple_mob/proc/leap_target_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/living/T = A.answer.value

	if(exterior_dist(get_turf(T), get_turf(src)) > 3) return

	if(!COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return

	if(incapacitated(INCAPACITATION_DISABLED))
		to_chat(src, "You cannot leap in your current state.")
		return

	STATE_SET(src, cooldowns, last_special, world.time + (1 SECOND))
	set_status_flags(status_flags | LEAPING)
	set_pixel_y(pixel_y + 10)

	act_message(src, T, null, MSG_OTHERS(span_danger("%U% leaps at %T%!")))
	throw_at(get_step(get_turf(T), get_dir(src, T)), 4, 1, src)
	play_sfx(src, SFX_EFFECTS_BODYFALL1)
	set_pixel_y(default_pixel_y)
	after(src, 0.5 SECONDS, PROC_REF(leap_land), with = list(T), keeps_dead = TRUE)

/mob/living/simple_mob/proc/leap_land(mob/living/T) as null
	if(status_flags & LEAPING) set_status_flags(status_flags & ~LEAPING)

	if(!T || !Adjacent(T))
		to_chat(src, span_warning("You miss!"))
		return

	if(ishuman(T))
		var/mob/living/carbon/human/H = T
		if(H.species.lightweight == 1)
			H.status_at_least(STAT_WEAKENED, 3)
			return
	var/armor_block = T.armor_against(INJURY_PAIN)
	T.injure(INJURY_PAIN, 20, null, src, flags = INJURE_ARMORED)
	if(prob(75))
		T.apply_effect(3, WEAKEN, armor_block)

// === merged from simple_mob_fluff.dm during hard-fork de-suffix. Placed in this file because it
// is the highest-positioned definer in the override chain for the members it
// sets, so every override stays after its base definition (resolution preserved). ===
/mob/living/simple_mob
	//speech sounds
	var/list/speech_sounds = list() /* ALLOW(instance_list): d: per-mob speech_sounds, sized at creation and filled in place; mobs are few */ //: list(/file)
	var/speech_chance = 75 as num //mobs can be a bit more emotive than carbon/humans
	var/speech_sound_enabled = TRUE as num

	//spitting projectiles
	var/spitting = 0 as num
	var/spit_projectile = null /* what our spit projectile is. Can be anything */ //: path|null

	//no stripping of simplemobs

/mob/living/simple_mob/RangedAttack(atom/A)
	if(!isnull(spit_projectile) && spitting)
		Spit(A)
	. = ..()

/mob/living/simple_mob/proc/toggle_speech_sounds() as num
	set name = "Toggle Species Speech Sounds"
	set desc = "Toggle if your species defined speech sound has a chance of playing on a Say"

	if(stat)
		to_chat(src, span_warning("You must be awake and standing to perform this action!"))
		return

	speech_sound_enabled = !speech_sound_enabled
	to_chat(src, "You will [speech_sound_enabled ? "now" : "no longer"] have a chance to play your species defined speech sound on a Say.")

	return TRUE

/mob/living/simple_mob/handle_speech_sound()
	if(speech_sound_enabled && speech_sounds && speech_sounds.len && prob(speech_chance))
		var/list/returns[2]
		returns[1] = sound(pick(speech_sounds))
		returns[2] = 50
		return returns
	. = ..()

// a unique named update_transforms override to allow simplemobs going horizontal on lay/stun.
// This will not make the mob horizontal if the mob has a icon_rest != null
// To use this, add an override in your simplemob subtype of update_transforms with NO . = ..()
// Example:
// /mob/living/simple_mob/my_mob/update_transforms()
// 		update_transform_horizontal()

/// A creature rolled to a random icon scale keeps its proportions: rolls(nameof(icon_scale_y), PROC_REF(roll_same_scale), from = list(nameof(icon_scale_x))).
/mob/living/simple_mob/proc/roll_same_scale(datum/roller/R) as num
	return icon_scale_x

/mob/living/simple_mob/proc/update_transform_horizontal() as null
	// First, get the correct size.
	var/desired_scale_x = size_multiplier * icon_scale_x
	var/desired_scale_y = size_multiplier * icon_scale_y

	// Here we differ from mob/living/update_transforms()

	// Taking some data from the /carbon/human/update_transform() entry
	var/matrix/M = matrix()
	var/anim_time = 3

	// If we're wanting to lay and there is no icon_rest sprite assigned, then...
	if( ( (stat == UNCONSCIOUS) || resting || incapacitated(INCAPACITATION_DISABLED) ) && !icon_rest )

		var/randn = rand(1, 2)
		if(randn <= 1) // randomly choose a rotation
			M.Turn(-90)
		else
			M.Turn(90)
		M.Scale(desired_scale_x, desired_scale_y)
		M.Translate(1,-6)
		set_layer(MOB_LAYER -0.01) // Fix for a byond bug where turf entry order no longer matters
	else
		M.Scale(desired_scale_x, desired_scale_y)
		M.Translate(0, (vis_height/2)*(desired_scale_y-1))
		set_layer(MOB_LAYER)

	// Animate instead of set. Original set left commented out
	// src.transform = M //
	animate(src, transform = M, time = anim_time)

/mob/living/simple_mob/proc/use_headset() as null
	set name = "Use Headset"
	set desc = "Opens your headset's GUI, if you have one."

	if(istype(mob_radio, /obj/item/radio/headset))
		mob_radio.tgui_interact(src)
	else
		to_chat(src, span_warning("Your mob does not have a radio in its radio slot."))

/mob/living/simple_mob/proc/use_pda() as null
	set name = "Use PDA"
	set desc = "Opens your PDA's GUI, if you have one."

	if(istype(myid, /obj/item/pda))
		myid.tgui_interact(src)
	else
		to_chat(src, span_warning("Your mob does not have a PDA in its ID slot."))

/mob/living/simple_mob/proc/hunting_vision_ends() as null
	to_chat(src, "Your concentration wears off.")
	sight -= SEE_MOBS

/mob/living/simple_mob/proc/build_friendly() as /list /*returns: list(text)*/
	return list("nuzzles")

/mob/living/simple_mob/proc/build_attacktext() as /list /*returns: list(text)*/
	return list("attacked")
