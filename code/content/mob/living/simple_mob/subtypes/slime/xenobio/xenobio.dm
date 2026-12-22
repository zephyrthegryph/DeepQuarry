// These slimes have the mechanics xenobiologists care about, such as reproduction, mutating into new colors, and being able to submit through fear.

/mob/living/simple_mob/slime/xenobio
	desc = "The most basic of slimes.  The grey slime has no remarkable qualities, however it remains one of the most useful colors for scientists."
	layer = MOB_LAYER + 1 // Need them on top of other mobs or it looks weird when consuming something.
	var/is_adult = FALSE as num // Slimes turn into adults when fed enough. Adult slimes are somewhat stronger, and can reproduce if fed enough.
	var/endurance_adult = 200 as num
	var/power_charge = 0 as num // Disarm attacks can shock someone if high/lucky enough.
	var/mob/living/victim = null // the person the slime is currently feeding on
	var/rainbow_core_candidate = TRUE as num // If false, rainbow cores cannot make this type randomly.
	var/mutation_chance = 30 as num // Odds of spawning as a new color when reproducing. Can be modified by certain xenobio products. Carried across generations of slimes.
	var/split_amount = 5 as num // Amount of children we will normally have. Half of that for dead adult slimes. Is NOT carried across generations.
	var/untamable = FALSE as num //Makes slime untamable via discipline.
	var/untamable_inheirit = FALSE as num //Makes slime inheirit its untamability.
	var/list/slime_mutation = list( /* ALLOW(instance_list): c: shared per type by per_type(..., per_type_own) in the type's CAPABILITIES block, so instances share one list */ //: list(path /mob/living/simple_mob/slime/xenobio)
		/mob/living/simple_mob/slime/xenobio/orange,
		/mob/living/simple_mob/slime/xenobio/metal,
		/mob/living/simple_mob/slime/xenobio/blue,
		/mob/living/simple_mob/slime/xenobio/purple
	)
	var/amount_grown = 0 as num // controls how long the slime has been overfed, if 10, grows or reproduces
	var/number = 0 as num // This is used to make the slime semi-unique for indentification.
	var/harmless = FALSE as num // Set to true when pacified. Makes the slime harmless, not get hungry, and not be able to grow/reproduce.

/// The slime this one split from (its constructor param, dropped once inherited).
/mob/living/simple_mob/slime/xenobio/var/tmp/mob/living/simple_mob/slime/xenobio/predecessor

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm).
/mob/living/simple_mob/slime/xenobio/proc/inherit_made(mob/living/simple_mob/slime/xenobio/from) as null
	if(from)
		inherit_information(from)

/// A wild slime is named for its colour, age and number (rolls(), after its number; a docile one keeps its name).
/mob/living/simple_mob/slime/xenobio/proc/roll_slime_name(datum/roller/R) as text
	return "[slime_color] [is_adult ? "adult" : "baby"] [initial(name)] ([number])"


// it lets go of its victim.
/mob/living/simple_mob/slime/xenobio/on_destroy(force as num)
	if(victim)
		stop_consumption() // Unbuckle us from our victim.
	..()

// TRUE while it is feeding on something.
/mob/living/simple_mob/slime/xenobio
	var/consuming = FALSE as num

/// The slime's sprite names follow its age and whether it is feeding.
/mob/living/simple_mob/slime/xenobio/proc/sync_slime_sprites(datum/act/A) as null
	set_icon_living(slime_living_state())
	set_icon_dead(slime_dead_state())
	set_icon_rest(icon_dead)

/mob/living/simple_mob/slime/xenobio/proc/slime_living_state() as text
	return "[icon_state_override ? "[icon_state_override] slime" : "slime"] [is_adult ? "adult" : "baby"][consuming ? " eating" : ""]"

/mob/living/simple_mob/slime/xenobio/proc/slime_dead_state() as text
	return "[icon_state_override ? "[icon_state_override] slime" : "slime"] [is_adult ? "adult" : "baby"] dead"

/mob/living/simple_mob/slime/xenobio/draw(datum/look/look)
	..()
	// The base drew from icon_living, which the reaction above refreshes; the names are derived here too so the draw never trails it.
	var/dead_state = slime_dead_state()
	look.life_state(src, slime_living_state(), dead_state, dead_state)

/mob/living/simple_mob/slime/xenobio/life_special(datum/seq_frame/life/F)
	if(src.stat != DEAD)
		after(src, 0, TYPE_PROC_REF(/mob/living/simple_mob/slime/xenobio, handle_nutrition))

		if(src.victim)
			src.handle_consumption()

	..()

/mob/living/simple_mob/slime/xenobio/examine(mob/user)
	. = ..()
	if(hat)
		. += "It is wearing \a [hat]."

	if(stat == DEAD)
		. += "It appears to be dead."
	else if(incapacitated(INCAPACITATION_DISABLED))
		. += "It appears to be incapacitated."
	else if(harmless)
		. += "It appears to have been pacified."
	//discipline/obedience/rabid mood lines moved into the modular
	// /mob/living/simple_mob/slime/xenobio/examine override which reads
	// /datum/slime_state instead of the deleted ai_holder.

/mob/living/simple_mob/slime/xenobio/proc/make_adult() as null
	if(is_adult)
		return

	set_is_adult(TRUE)
	set_melee_damage_lower(round(melee_damage_lower * 2)) // 20
	set_melee_damage_upper(round(melee_damage_upper * 2)) // 30
	set_endurance(endurance_adult)
	set_max_nutrition(1200)
	amount_grown = 0
	update_name()

/mob/living/simple_mob/slime/xenobio/proc/make_baby() as null
	if(!is_adult)
		return

	set_is_adult(FALSE)
	set_melee_damage_lower(round(melee_damage_lower / 2)) // 20
	set_melee_damage_upper(round(melee_damage_upper / 2)) // 30
	set_endurance(initial(endurance))
	set_max_nutrition(living_rules_of_type(type).max_nutrition)
	set_nutrition(400)
	amount_grown = 0
	update_name()

/mob/living/simple_mob/slime/xenobio/proc/update_name() as null
	if(harmless) // Docile slimes are generally named, so we shouldn't mess with it.
		return
	name = "[slime_color] [is_adult ? "adult" : "baby"] [initial(name)] ([number])"
	set_real_name(name)


/mob/living/simple_mob/slime/proc/update_allowed_vore_types(allowed as num, harmless as num) as null
	if(harmless) // If we're harmless, we should always be able to be eaten.
		allowed = TRUE
	var/setting = allowed ? PREF_YES : PREF_NO
	pref_set(src, PREF_SPONT_PREY, setting)
	pref_set(src, PREF_STUMBLE_VORE, setting)
	pref_set(src, PREF_SLIP_VORE, setting)
	pref_set(src, PREF_DROP_VORE, setting)
	pref_set(src, PREF_THROW_VORE, setting)




// These are verbs so that player slimes can evolve/split.
/mob/living/simple_mob/slime/xenobio/proc/evolve_ready(datum/act/op/A) as text
	if(stat)
		return span_warning("I must be conscious to do this...")
	if(harmless)
		return span_warning("I have been pacified. I cannot evolve...")
	return null

/mob/living/simple_mob/slime/xenobio/proc/evolve() as null
	if(!is_adult)
		if(amount_grown >= 10)
			make_adult()
		else
			to_chat(src, span_warning("I am not ready to evolve yet..."))
	else
		to_chat(src, span_warning("I have already evolved..."))

/mob/living/simple_mob/slime/xenobio/proc/evolve_op(datum/act/op/A) as null
	evolve()

/mob/living/simple_mob/slime/xenobio/proc/reproduce_ready(datum/act/op/A) as text
	if(stat)
		return span_warning("I must be conscious to do this...")
	if(harmless)
		return span_warning("I have been pacified. I cannot reproduce...")
	return null

/mob/living/simple_mob/slime/xenobio/proc/reproduce() as null
	if(is_adult)
		if(amount_grown >= 10)
			// Check if there's enough 'room' to split.
			var/list/nearby_things /*: list(/atom) */ = exterior_orange(1, src)
			var/free_tiles = 0
			for(var/turf/T in nearby_things)
				var/free = TRUE
				if(T.density) // No walls.
					continue
				for(var/atom/movable/AM in contents_of(T))
					if(istype(AM, /mob/living/simple_mob/slime) || !(AM.CanPass(src, T)))
						free = FALSE
						break
				for(var/atom/movable/AM in get_turf(src))
					if(!(AM.CanPass(src, T)) && !(AM == src))
						free = FALSE
						break

				if(free)
					free_tiles++

			if(free_tiles < split_amount-1) // Three free tiles are needed, as four slimes are made and the 4th tile is from the center tile that the current slime occupies.
				to_chat(src, span_warning("It is too cramped here to reproduce..."))
				return

			var/list/babies /*: list(/mob/living/simple_mob/slime/xenobio|null) */ = list()
			for(var/i = 1 to split_amount)
				babies.Add(make_new_slime(no_step = i))

			var/mob/living/simple_mob/slime/new_slime = pick(babies)
			new_slime.set_universal_speak(universal_speak)
			move_player(src, new_slime, "slime split")
			replaced_by(src, new_slime)
		else
			to_chat(src, span_warning("I am not ready to reproduce yet..."))
	else
		to_chat(src, span_warning("I have not evolved enough to reproduce yet..."))

/mob/living/simple_mob/slime/xenobio/proc/reproduce_op(datum/act/op/A) as null
	reproduce()

// Used when reproducing or dying.
/mob/living/simple_mob/slime/xenobio/proc/make_new_slime(desired_type, no_step as num) as /mob/living/simple_mob/slime/xenobio
	var/t = src.type
	if(desired_type)
		t = desired_type
	if(prob(mutation_chance / 10))
		t = /mob/living/simple_mob/slime/xenobio/rainbow
	else if(prob(mutation_chance) && slime_mutation.len)
		t = slime_mutation[rand(1, slime_mutation.len)]
	var/mob/living/simple_mob/slime/xenobio/baby = new t(loc, src)

	// Handle 'inheriting' from parent slime.
	baby.mutation_chance = mutation_chance
	baby.power_charge = round(power_charge / 4)

	if(!istype(baby, /mob/living/simple_mob/slime/xenobio/rainbow))
		baby.unity = unity
	if(untamable_inheirit)
		baby.untamable = untamable
	baby.untamable_inheirit = untamable_inheirit
	baby.set_faction(mob_rules_of(src).faction)
	for(var/mob/living/friend as anything in friends)
		rel_add(baby, nameof(baby.friends), friend)

	if(no_step != 1)
		step_away(baby, src)
	return baby

/mob/living/simple_mob/slime/xenobio/get_description_interaction(mob/viewer)
	var/list/results = list()

	if(!stat)
		results += "[desc_panel_image("slimebaton", viewer)]to stun the slime, if it's being bad."

	results += ..(viewer)

	return results

/mob/living/simple_mob/slime/xenobio/get_mechanics_info(list/additional_information /*: list(text) */)
	var/list/lines /*: list(null|text) */ = list()
	var/intro_line = "Slimes are generally the test subjects of Xenobiology, with different colors having different properties.  \
	They can be extremely dangerous if not handled properly."
	lines.Add(intro_line)
	lines.Add(null) // To pad the line breaks.

	var/list/rewards /*: list(null|text) */ = list()
	for(var/potential_color in slime_mutation)
		var/mob/living/simple_mob/slime/S /*: path /mob/living/simple_mob/slime */ = potential_color
		rewards.Add(initial(S.slime_color))
	var/reward_line = "This color of slime can mutate into [english_list(rewards)] colors, when it reproduces. It will do so when it has eatten enough."
	lines.Add(reward_line)
	lines.Add(null)

	if(LAZYLEN(additional_information))
		lines += additional_information
	return lines.Join("\n")


/// A slime-calming or slime-enraging wave reaches this slime: a harmless (pacified) one ignores it; an unplayed one relaxes or rages, then
/// the berserk effect of every slime (/mob/living/simple_mob/slime/feel_slime_mood_wave()).
/mob/living/simple_mob/slime/xenobio/feel_slime_mood_wave(calm as num) as null
	if(stat || harmless)
		return
	if(!client)
		if(calm)
			relax()
		else
			enrage()
	return ..()
