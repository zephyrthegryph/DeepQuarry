//Called when the mob is hit with an item in combat.
/mob/living/carbon/resolve_item_attack(obj/item/I, mob/living/user, target_zone as text, stance = I_HURT as text)
	if(check_neckgrab_attack(I, user, target_zone, stance))
		return null
	return ..()

/mob/living/carbon/standard_weapon_hit_effects(obj/item/I, mob/living/user, effective_force as num, blocked as num, hit_zone as text, stance = I_HURT as text)
	if(!effective_force || blocked >= 100)
		return 0

	// The harm goes through injure(), whose armour stage can also turn the edge.
	receive_weapon_hit(I, user, effective_force, zone = hit_zone, silent = FALSE)

	//Melee weapon embedded object code.
	if (I && I.obj_damage_type() == BRUTE && !I.anchored && !is_robot_module(I) && I.embed_chance_now() > 0)
		var/weapon_sharp = is_sharp(I)
		var/hit_embed_chance = I.embed_chance_now()
		if(armor_turns_edge(INJURY_CUT, blocked)) // Armour that turns the edge also keeps the blade from lodging.
			weapon_sharp = FALSE
			hit_embed_chance = combat_of(I).force/(I.w_class*3)
		var/damage = effective_force
		if (blocked)
			damage *= (100 - blocked)/100
			hit_embed_chance *= (100 - blocked)/100

		//blunt objects should really not be embedding in things unless a huge amount of force is involved
		var/embed_threshold = weapon_sharp? 5*I.w_class : 15*I.w_class

		if(damage > embed_threshold && prob(hit_embed_chance))
			src.embed(I, hit_zone)

	return 1

// Attacking someone with a weapon while they are neck-grabbed
/mob/living/carbon/proc/check_neckgrab_attack(obj/item/W, mob/user, hit_zone as text, stance = I_HURT as text) as num
	if(stance == I_HURT)
		for(var/obj/item/grab/G in src?.grabbed_by_list())
			if(G?.grab_assailant() == user)
				if(G.state >= GRAB_AGGRESSIVE)
					if(hit_zone == BP_TORSO && shank_attack(W, G, user))
						return 1
				if(G.state >= GRAB_NECK)
					if(hit_zone == BP_HEAD && attack_throat(W, G, user, hit_zone))
						return 1
	return 0


// Knifing
/mob/living/carbon/proc/attack_throat(obj/item/W, obj/item/grab/G, mob/user) as num

	if(!combat_of(W).edge || !combat_of(W).force || W.obj_damage_type() != BRUTE)
		return 0 //unsuitable weapon

	STATE_SET(user, cooldowns, next_move, world.time + (20)) //also should prevent user from triggering this repeatedly
	perform_op(user, src, "slit_throat", W, ORIGIN_SYSTEM, AUTH_PHYSICAL)
	return TRUE

MSG_DEF(throat/slit, null, span_danger("%U% begins to slit %T%'s throat with %I%!"))

/// The grab `user` holds on this mob, if any.
/mob/living/carbon/proc/grab_held_by(mob/user) as /obj/item/grab
	for(var/obj/item/grab/G in src?.grabbed_by_list())
		if(G?.grab_assailant() == user)
			return G
	return null

/mob/living/carbon/proc/attack_throat_carbon_done(datum/act/op/A) as num
	var/obj/item/W = A.held
	var/mob/user = A.actor
	var/obj/item/grab/G = grab_held_by(user)
	if(!G || !W) //check that we still have a grab
		return 0

	var/damage_mod = 1
	//presumably, if they are wearing a helmet that stops pressure effects, then it probably covers the throat as well
	var/obj/item/clothing/head/helmet = get_equipped_item(SLOT_ID_HEAD)
	if(istype(helmet) && (worn_of(helmet).covers & HEAD) && (protection_of(helmet).min_pressure != null)) // Both min- and max_pressure_protection must be set for it to function at all, so we can just check that one is set.
		//we don't do an armor_check here because this is not an impact effect like a weapon swung with momentum, that either penetrates or glances off.
		damage_mod = 1.0 - min(body.worn_armor(HEAD, MELEE), 100) / 100

	var/total_damage = 0
	for(var/i in 1 to 3)
		var/damage = min(combat_of(W).force*1.5, 20)*damage_mod
		receive_weapon_hit(W, user, damage, zone = BP_HEAD, silent = FALSE, armored = FALSE)
		total_damage += damage

	// Blood floods the cut airway: a deep enough cut closes it.
	var/aspirated = total_damage >= 40 ? 60 : total_damage
	if(aspirated)
		body?.afflict(/datum/affliction/airway_obstruction, null, aspirated)

	if(total_damage)
		if(aspirated >= 40)
			act_message(user, src, others = span_danger("%U% slit %T%'s throat open with %I%!"), item = W)
		else
			act_message(user, src, others = span_danger("%U% cut %T%'s neck with %I%!"), item = W)

		if(sounds_of(W).hit)
			playsound(src, sounds_of(W).hit, 50, 1, -1)

	G.note_action()
	flick(G.hud.icon_state, G.hud)

	add_attack_logs(user,src,"Knifed (throat slit)")

	return 1

/mob/living/carbon/proc/shank_attack(obj/item/W, obj/item/grab/G, mob/user, hit_zone as text) as num

	if(!combat_of(W).sharp || !combat_of(W).force || W.obj_damage_type() != BRUTE)
		return 0 //unsuitable weapon

	act_message(user, src, others = span_danger("%U% plunges %I% into %T%!"), item = W)

	var/damage = shank_armor_helper(W, G, user)
	receive_weapon_hit(W, user, damage, zone = BP_TORSO, silent = FALSE, armored = FALSE)

	if(sounds_of(W).hit)
		playsound(src, sounds_of(W).hit, 50, 1, -1)

	add_attack_logs(user,src,"Knifed (shanked)")

	return 1

/mob/living/carbon/proc/shank_armor_helper(obj/item/W, obj/item/grab/G, mob/user) as num
	var/damage = combat_of(W).force
	var/damage_mod = 1
	if(combat_of(W).edge)
		damage = damage * 1.25 //small damage bonus for having sharp and edge

	// Whatever is worn over the chest, combined (worn protection cache).
	damage_mod = 1 - min(body?.worn_armor(UPPER_TORSO, MELEE), 100) / 100

	damage = damage * damage_mod

	return damage

/// Carbons react to every injury after it lands (pain noises; humans add
/// suit breaches, damage overlays and husking — see on_injured()).
/mob/living/carbon/injure(kind as num, amount as num, zone /*: text|/obj/item/organ|/datum/robot_component|null */ = null, datum/source = null, armor_pen = 0 as num, affliction /*: path */ = null, flags = NONE as num)
	. = ..()
	if(.)
		on_injured(kind, ., zone, source, flags)

/// Post-injury reactions. `amount` is what the body actually received.
/mob/living/carbon/proc/on_injured(kind as num, amount as num, zone as text, datum/source, flags as num) as null
	if(flags & INJURE_SILENT)
		return
	if(!(can_feel_pain() || (HAS_SYNTHETIC_BIOLOGY(src) && synth_cosmetic_pain)))
		return
	injury_pain_noise(amount)

/// Pain emotes scaled by the size of the hit and the species' pain sensitivity:
/// 50 incoming at 0.6 sensitivity is prob 30 * 1.5, etc.
/mob/living/carbon/proc/injury_pain_noise(amount as num) as null
	if(isbelly(loc)) // No pain noises inside bellies.
		return
	var/pain_noise = species ? amount * incoming_injury_factor(INJURY_CATEGORY_PAIN) : amount * rand(0.5, 1.5)
	switch(amount)
		if(-INFINITY to 0)
			return
		if(0 to 25)
			if(prob(pain_noise))
				emote("pain")
		if(25 to 50)
			if(prob(pain_noise * 1.5))
				emote("pain")
		if(50 to INFINITY)
			if(prob(pain_noise * 3)) // More likely, most severe damage.
				emote("pain")
