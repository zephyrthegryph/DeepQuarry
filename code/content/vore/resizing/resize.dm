/**
 * target stepped onto us while we lie down; `stance` is target's input stance (the movement entry,
 * /mob/living/Crossed in living_movement.dm, reads it). Our own posture is our combat_mode.
 */
/mob/living/proc/handle_micro_crossed_by(mob/living/target, stance as text) as null
	if(istype(target) && src.lying && target.loc && target?.buckled_to() != src)
		// src.lying being true means that in theory this code shouldn't run at the same time as the existing code for this in Bump. Probably.
		// And optionally, this could be gated behind another preference, to prevent stunlock being abused.
		if((movement_of(src).always_swap || (!combat_mode || src.restrained()) && (stance == I_HELP || target.restrained())) && target.canmove && target.handle_micro_bump_helping(src))
			return
		if(!(stance == I_HELP || target.restrained()))
			if(pref_allowed(src, target, PREF_STEP))
				target.handle_micro_bump_other(src, 0, stance)
			else
				target.handle_micro_bump_other(src, 1, stance)


// Adding needed defines to /mob/living
// Note: Polaris had this on /mob/living/carbon/human We need it higher up for animals and stuff.
/mob
	var/center_offset = 0.5 as num				// Center offset for uneven scaling symmetry.
	var/offset_override = TRUE as num			// Pref toggle for center offset.

// Define holder_type on types we want to be scoop-able
/mob/living/carbon/human
	holder_type = /obj/item/holder/micro

// Let the robots have some fun too
/mob/living/silicon/robot
	holder_type = /obj/item/holder/micro

// The reverse lookup of player_sizes_list, number to name.
/proc/player_size_name(size_multiplier as num) as text
	// (This assumes list is sorted big->small)
	for(var/N in GLOB.player_sizes_list)
		. = N // So we return the smallest if we get to the end
		if(size_multiplier >= GLOB.player_sizes_list[N])
			return N

/**
 * The one answer to "how big is this mob" for every interaction: pick-up, step-on, grab, throw, seat, vent, vore fit.
 * A human at scale 1 is 1. It is the character's scale (size_multiplier) times its body class (mob_size over MOB_MEDIUM: a Teshari or a
 * monkey is MOB_SMALL, so 0.5 at scale 1; a human scaled to half is 0.5 too), so scale and species can never disagree.
 * Raw size_multiplier is the drawn scale only (icon transform, resize()); mob_size is the body class only (species, simple mobs, traits).
 * Set micro to TRUE for interactions where you are the small one (the Light/Heavy Frame traits shift it), FALSE where you are the large one.
 */
/mob/proc/get_effective_size(micro = FALSE as num) as num
	return 100000 //Whatever it is, it's too big to pick up, or it's a ghost, or something.

/mob/living/get_effective_size(micro = FALSE as num)
	return size_multiplier * MOB_CLASS_SIZE(mob_size)

/mob/living/carbon/human/get_effective_size(micro = FALSE as num)
	var/effective_size = ..()
	if(micro)
		effective_size += species.micro_size_mod
	else
		effective_size += species.macro_size_mod
	return effective_size

/**
 * The one answer to "how heavy is this mob": its body weight (the weight pref and weight gain, pounds for a human-sized frame) carried by its
 * effective size, squared (twice as big is four times the mass: the game stretches sprites, not volumes, and this keeps the old "a human of
 * 325 lb or a 1.75 scale is heavy" thresholds where they were). A Teshari at scale 1 is a quarter of the same pref on a human; a human
 * scaled down to Teshari size weighs the same as the Teshari.
 */
/mob/living/proc/get_effective_weight() as num
	var/effective_size = max(get_effective_size(FALSE), 0)
	return STATE_GET(src, bodyweight, weight) * effective_size * effective_size

/// How much larger this mob is than `other`, in effective size (negative when smaller). The one pair every step-on, scoop and step-over
/// check compares to its threshold: we count as the large one, they as the small one.
/mob/living/proc/size_over(mob/living/other) as num
	return get_effective_size(FALSE) - other.get_effective_size(TRUE)

/atom/movable/proc/size_range_check(size_select as num) as num		//both objects and mobs needs to have that
	var/area/A = get_area(src) //Get the atom's area to check for size limit.
	size_select = size_select / 100
	if((!A?.flag_check(AREA_ALLOW_LARGE_SIZE) && (size_select > RESIZE_MAXIMUM || size_select < RESIZE_MINIMUM)) || (size_select > RESIZE_MAXIMUM_DORMS || size_select < RESIZE_MINIMUM_DORMS))
		return FALSE
	return TRUE

/atom/movable/proc/has_large_resize_bounds() as num
	var/area/A = get_area(src) //Get the atom's area to check for size limit.
	return A ? A.flag_check(AREA_ALLOW_LARGE_SIZE) : FALSE

/proc/is_extreme_size(size as num) as num
	return (size < RESIZE_MINIMUM || size > RESIZE_MAXIMUM)


/**
 * Resizes the mob immediately to the desired mod, animating it growing/shrinking.
 * It can be used by anything that calls it.
 *
 * `resize()`, not a body factor, stays the single writer of `size_multiplier` (the drawn scale; get_effective_size() is what interactions read).
 * Body factors (code/modules/body/factors.dm) model quantities that many
 * independent sources contribute to and that get recombined into one flat
 * number on demand -- a good fit for STAT_SCALE_MULT_X/Y, which are exactly
 * that: a pure cosmetic sprite-scale multiplier folded in from species,
 * forms and modifiers, read only by the icon transform.
 *
 * `size_multiplier` is a different kind of thing. It is not purely cosmetic:
 * it drives clamping against the map's pixel-size limit, a resize_guard
 * component for extreme sizes, human clothing-stripping thresholds, and
 * animated grow/shrink + aura effects -- all imperative, order-dependent
 * side effects that happen exactly once per call, not something to
 * transparently recombine from N concurrent sources on every read. It is
 * also read directly, as a plain instance var, in roughly 280 places across
 * vore/holder/digestion/grab mechanics (get_effective_size(), belly
 * fullness, digestion nutrition, macro/micro pickup math, ...) that expect a
 * single settled number, not something that would need to call through a
 * factor accessor. Turning it into a factor would mean rebuilding all of
 * that around a reactive recombine-on-read model for comparatively little
 * benefit, since size only ever has one contributor active at a time in
 * practice (see the bluespace collar's ratio-based restore below, which
 * already solves the actual multi-source clobber this file used to have).
 *
 * So: every writer of size_multiplier (mob_spawner.dm, appearance_changer.dm,
 * the bluespace collar in accessory.dm) is required to route through this
 * proc rather than writing size_multiplier directly, but resize() itself
 * remains a plain imperative setter, not a factor consumer.
 *
 * Arguments:
 * * new_size - Not documented yet.
 * * animate - Not documented yet. Default: TRUE
 * * uncapped - Not documented yet. Default: FALSE
 * * ignore_prefs - Not documented yet. Default: FALSE
 * * aura_animation - Not documented yet. Default: TRUE
 * * allow_stripping - Not documented yet.  Default: FALSE
 */
/mob/living/proc/resize(new_size as num, animate = TRUE as num, uncapped = FALSE as num, ignore_prefs = FALSE as num, aura_animation = FALSE as num, allow_stripping = FALSE as num) as num // Disable aura_animation. Too expensive for something you can't even see.
	if(!uncapped)
		if(isStationLevel(read_once(z)) && CONFIG_GET(flag/pixel_size_limit))
			var/size_diff = ((runechat_y_offset() / size_multiplier) * new_size) // This returns 32 multiplied with the new size
			var/size_cap = world.icon_size * RESIZE_MAXIMUM //Grace for non-humanoids so they don't get forcibly shrunk.
			if(size_diff - size_cap  > 0)
				var/real_diff = size_cap / size_diff // Returns our diff based on the offset to world size
				new_size *= real_diff // Applies our diff to the new size
				new_size = clamp(new_size, RESIZE_MINIMUM, RESIZE_MAXIMUM) //If the sprite is below 32, we clamp it to only go to the resize max.
		else
			new_size = clamp(new_size, RESIZE_MINIMUM, RESIZE_MAXIMUM)
		revoke(src, /datum/capability/resize_guard, src)
	else if(has_large_resize_bounds())
		if(is_extreme_size(new_size))
			grant(src, /datum/capability/resize_guard, src)
		else
			revoke(src, /datum/capability/resize_guard, src)

	if(size_multiplier == new_size)
		return 1

	var/change = new_size - size_multiplier
	set_size_multiplier(new_size) //Change size_multiplier so that other items can interact with them

	if(animate)
		var/duration = (abs(change)+0.25) SECONDS
		var/matrix/resize = matrix() // Defines the matrix to change the player's size
		var/special_x = 1
		var/special_y = 1
		if(ishuman(src))
			var/mob/living/carbon/human/H = src
			var/datum/species/S = H.species
			special_x = S.icon_scale_x
			special_y = S.icon_scale_y
			if(fuzzy || offset_override)
				set_center_offset(0)
			else
				set_center_offset(S.center_offset)
		resize.Scale(new_size * icon_scale_x * special_x, new_size * icon_scale_y * special_y) //Change the size of the matrix
		resize.Translate(center_offset * size_multiplier * icon_scale_x * special_x, (vis_height/2) * (new_size - 1)) //Move the player up in the tile so their feet align with the bottom
		animate(src, transform = resize, time = duration) //Animate the player resizing

		if(aura_animation)
			var/aura_grow_to = change > 0 ? 2 : 0.5
			var/aura_anim_duration = 5
			var/aura_offset = change > 0 ? 0 : 10
			var/aura_color = size_multiplier > new_size ? "#FF2222" : "#2222FF"
			var/aura_loops = round((duration)/aura_anim_duration)

			animate_aura(src, color = aura_color, offset = aura_offset, anim_duration = aura_anim_duration, loops = aura_loops, grow_to = aura_grow_to)
	else
		update_transform() //Lame way

/mob/living/carbon/human/resize(new_size as num, animate = TRUE as num, uncapped = FALSE as num, ignore_prefs = FALSE as num, aura_animation = FALSE as num, allow_stripping = FALSE as num) // Disable aura_animation. Too expensive for something you can't even see.
	if(!pref_allowed(src, null, PREF_RESIZE) && !ignore_prefs)
		return 1
	var/previous_scale = size_multiplier
	. = ..()
	var/size_difference = previous_scale - size_multiplier
	if((allow_stripping == TRUE) && ((size_difference >= 0.3) || (size_difference <= -0.3)))
		var/size_strip = read_once(vore_prefs.size_strip_preference) // a profile record holds data only: sampled
		if(size_strip == SIZESTRIP_ITEMS)
			drop_all_clothing(FALSE)
		else if(size_strip == SIZESTRIP_ALL)
			drop_all_clothing(TRUE)
	if(LAZYLEN(hud_list) && living_rules_of(src).has_huds)
		var/new_y_offset = vis_height * (size_multiplier - 1)
		for(var/index = 1 to hud_list.len)
			var/image/HI = grab_hud(index)
			HI.pixel_y = new_y_offset
			apply_hud(index, HI)

// Optimize mannequins - never a point to animating or doing HUDs on these.
/mob/living/carbon/human/dummy/mannequin/resize(new_size as num, animate = TRUE as num, uncapped = FALSE as num, ignore_prefs = FALSE as num, aura_animation = TRUE as num, allow_stripping = FALSE as num)
	set_size_multiplier(new_size)

/**
 * Verb proc for a command that lets players change their size OOCly.
 * Ace was here! Redid this a little so we'd use math for shrinking characters. This is the old code.
 */

/mob/living/proc/set_size() as null
	set name = "Adjust Mass"

	open_request(src, /datum/prompt/number/personal_mass, PROC_REF(personal_mass_answered), answerer = src, default = size_multiplier * 100)

/datum/prompt/number/personal_mass
	question = "Adjust your mass to be a size between 25 to 200% (or 1% to 600% in dormitories). (DO NOT ABUSE)"
	title = "Pick a Size"
	timeout = 0
	min_value = 1
	max_value = 600

/mob/living/proc/personal_mass_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	. = personal_mass_apply(A.answer.value)
	SStgui.update_uis(src)
	return .

/mob/living/proc/personal_mass_apply(new_size) as null
	if(size_range_check(new_size))
		resize(new_size/100, uncapped = has_large_resize_bounds(), ignore_prefs = TRUE)

/**
 * Attempt to scoop up this mob up into M's hands, if the size difference is large enough.
 * @return false if normal code should continue, 1 to prevent normal code.
 */
/mob/living/proc/attempt_to_scoop(mob/living/M, mob/living/G, ignore_size = FALSE as num, stance = I_HELP as text) as num //second one is for the Grabber, only exists for animals to self-grab; `stance` is M's (the scooper's) stance
	if(src == M)
		return FALSE
	if(!(pref_allowed(src, M, PREF_PICKUP) && STATE_GET(M, living_misc, pickup_active)))
		return FALSE
	if(stance != I_HELP)
		return FALSE
	var/size_diff = M.size_over(src)
	if(!STATE_GET(src, living_misc, holder_default) && holder_type)
		STATE_SET(src, living_misc, holder_default, holder_type)
	if(!istype(M))
		return FALSE
	if(isanimal(M))
		var/mob/living/simple_mob/SA = M
		if(!SA.has_hands)
			return FALSE
	if(size_diff >= 0.50 || size_diff >= get_effective_size() || ignore_size)
		if(src?.buckled_to())
			to_chat(src,span_notice("You have to unbuckle \the [src] before you pick them up."))
			return FALSE
		set_holder_type(/obj/item/holder/micro)
		var/obj/item/holder/m_holder = get_scooped(M, G)
		if (m_holder)
			return TRUE
		else
			return FALSE; // Unable to scoop, let other code run

#define STEP_TEXT_OWNER(x) "[replacetext(x,"%prey",tmob)]"
#define STEP_TEXT_PREY(x) "[replacetext(x,"%owner",src)]"
/**
 * Handle bumping into someone in help stance.
 * Called from /mob/living/Bump() in the 'brohugs all around' section.
 * @return false if normal code should continue, true to prevent normal code.
 */
/mob/living/proc/handle_micro_bump_helping(mob/living/tmob) as num
	if(is_incorporeal() || tmob.is_incorporeal())
		return FALSE
	//Riding and being moved to us or something similar
	if(tmob in src?.buckled_mob_list())
		return TRUE

	//Both small! Go ahead and go.
	if(get_effective_size(TRUE) <= RESIZE_A_SMALLTINY && tmob.get_effective_size(TRUE) <= RESIZE_A_SMALLTINY)		// For help interaction just assume both are 'smol'
		return TRUE

	//Worthy of doing messages at all
	if(abs(get_effective_size(TRUE) - tmob.get_effective_size(TRUE)) >= 0.50)
		var/src_message = null
		var/tmob_message = null

		//Smaller person being stepped onto
		if(get_effective_size(TRUE) > tmob.get_effective_size(TRUE) && ishuman(src))
			src_message = "You carefully step over [tmob]."
			tmob_message = "[src] steps over you carefully!"
			var/mob/living/carbon/human/H = src
			if(H.flying)
				return TRUE //Silently pass without a message.
			if(istaurtail(H.tail_style))
				var/datum/sprite_accessory/tail/taur/tail = H.tail_style
				src_message = tail.msg_owner_help_run
				tmob_message = tail.msg_prey_help_run

		//Smaller person stepping under larger person
		else if(get_effective_size(TRUE) < tmob.get_effective_size(TRUE) && ishuman(tmob))
			src_message = "You run between [tmob]'s legs."
			tmob_message = "[src] runs between your legs."
			var/mob/living/carbon/human/H = tmob
			if(istaurtail(H.tail_style))
				var/datum/sprite_accessory/tail/taur/tail = H.tail_style
				src_message = tail.msg_prey_stepunder
				tmob_message = tail.msg_owner_stepunder

		if(src_message)
			to_chat(src, span_filter_notice("[STEP_TEXT_OWNER(src_message)]"))
		if(tmob_message)
			to_chat(tmob, span_filter_notice("[STEP_TEXT_PREY(tmob_message)]"))
		return TRUE
	return FALSE

/**
 * Handle bumping into someone without mutual help.
 * Called from /mob/living/Bump(); `stance` is our (the bumper's) input stance, read there.
 *
 * @return false if normal code should continue, 1 to prevent normal code.
 */
/mob/living/proc/handle_micro_bump_other(mob/living/tmob, nofetish = 0 as num, stance = I_HURT as text) as num // changed a lot in this whole proc tbh, to bring back micro combat balance
	ASSERT(istype(tmob))
	//If we're flying, don't do any special interactions.
	if(src.flying)
		return
	//If the prey is flying, don't smush them.
	if(tmob.flying)
		return
	//We can't be stepping on anyone
	if(!canmove || src?.buckled_to())
		return
	if(is_incorporeal() || tmob.is_incorporeal())
		return

	//Riding and being moved to us or something similar
	if(tmob in src?.buckled_mob_list())
		return TRUE

	//Test/set if human
	var/mob/living/carbon/human/pred = src
	if(!istype(pred))
		//If we're not human, can't do the steppy
		return FALSE

	var/mob/living/carbon/human/prey = tmob
	var/can_pass = TRUE
	var/size_ratio_needed = (stance == I_DISARM || stance == I_HURT) ? 0.75 : (stance == I_GRAB ? 0.5 : 0)
	if (isturf(prey.loc))
		for (var/atom/movable/M in prey.loc)
			if (prey == M || pred == M)
				continue
			if (isliving(M))
				var/mob/living/L = M
				if (!M.CanPass(src, prey.loc) && !(size_over(L) >= size_ratio_needed || L.lying))
					can_pass = FALSE
				continue
			if (!M.CanPass(src, prey.loc))
				can_pass = FALSE
	if(!istype(prey) || !can_pass)
		//If they're not human, steppy shouldn't happen
		return FALSE

	// We need to be above a certain size ratio in order to do anything to the prey.
	// For DISARM and HURT stance, this is >=0.75, for GRAB it is >=0.5
	var/size_ratio = size_over(tmob)
	if((stance == I_GRAB || stance == I_DISARM) && size_ratio < 0.5) // more step changes
		return FALSE
	if(stance == I_HURT && size_ratio < 0.75)
		return FALSE
	if(stance == I_HELP) // Theoretically not possible, but just in case.
		return FALSE

	// removed chance to dodge steppies. Get rng out of my combat.
	now_pushing = 0
	forceMove(tmob.loc)
	if(stance != I_HELP)
		if(tmob.get_effective_size(TRUE) > 0.75 && nofetish) //So we can stun micros with step mechanics off, but prevent macros from stunning regular heights
			to_chat(pred, span_danger("You pass over [tmob.name]."), type = MESSAGE_TYPE_INFO)
			to_chat(prey, span_danger("[src.name] passes over you."), type = MESSAGE_TYPE_INFO)
			return FALSE
		tmob.set_resting(1)
		tmob.status_at_least(STAT_WEAKENED, 3) // do both regardless of stance, dummy
		if(nofetish)
			to_chat(pred, span_danger("You casually knock [tmob.name] over."))
			to_chat(prey, span_danger("[src.name] casually knocks you over."))
			return TRUE

	var/size_damage_multiplier = size_over(tmob)
	// This technically means that I_GRAB will set this value to the same as I_HURT, but
	// I_GRAB won't ever trigger the damage-giving code, so it doesn't matter.
	// I_HURT: Rand 1-3 multiplied by 1 min or 1.75 max. 1 min 5.25 max damage to each limb.
	// I_DISARM: Inflict some pain (INJURY_PAIN) on the smaller.
	//           Since stunned is broken, let's do this. Rand 15-30 multiplied by 1 min or 1.75 max. 15 holo to 52.5 holo, depending on RNG and size differnece.
	var/damage = (stance == I_DISARM) ? (rand(15, 30) * size_damage_multiplier) : (rand(1, 3) * size_damage_multiplier)
	// I_HURT only
	var/calculated_damage = damage / 2 //This will sting, but not kill. Does .5 to 2.625 damage, randomly, to each limb.

	var/message_pred = null
	var/message_prey = null
	var/datum/sprite_accessory/tail/taur/tail = null
	if(istaurtail(pred.tail_style))
		tail = pred.tail_style
	if(!nofetish) // Brings back mandatory step mechanics, circumvents the fetish stuff if no pref match
		if(stance == I_GRAB)
			// You can only grab prey if you have no shoes on. And both of you are cool with it.
			if(pred.get_equipped_item(SLOT_ID_SHOES) || !(pref_allowed(pred, prey, PREF_PICKUP)))
				message_pred = "You step down onto [prey], squishing them and forcing them down to the ground!"
				message_prey = "[pred] steps down and squishes you with their foot, forcing you down to the ground!"
				if(tail)
					message_pred = STEP_TEXT_OWNER(tail.msg_owner_grab_fail)
					message_prey = STEP_TEXT_PREY(tail.msg_prey_grab_fail)
				add_attack_logs(pred, prey,"Grabbed underfoot ([tail ? "taur" : "nontaur"], shoes)")
			else
				message_pred = "You pin [prey] down onto the floor with your foot and curl your toes up around their body, trapping them inbetween them!"
				message_prey = "[pred] pins you down to the floor with their foot and curls their toes up around your body, trapping you inbetween them!"
				if(tail)
					message_pred = STEP_TEXT_OWNER(tail.msg_owner_grab_success)
					message_prey = STEP_TEXT_PREY(tail.msg_prey_grab_success)
				equip_to_slot_if_possible(prey.get_scooped(pred), SLOT_ID_SHOES, 0, 1)
				add_attack_logs(pred, prey, "Grabbed underfoot ([tail ? "taur" : "nontaur"], no shoes)")

		if(m_intent == I_RUN)
			switch(stance)
				if(I_DISARM)
					message_pred = "You quickly push [prey] to the ground with your foot!"
					message_prey = "[pred] pushes you down to the ground with their foot!"
					if(tail)
						message_pred = STEP_TEXT_OWNER(tail.msg_owner_disarm_run)
						message_prey = STEP_TEXT_PREY(tail.msg_prey_disarm_run)
					add_attack_logs(pred, prey, "Pinned underfoot (run, no halloss)")
				if(I_HURT)
					message_pred = "You carelessly step down onto [prey], crushing them!"
					message_prey = "[pred] steps carelessly on your body, crushing you!"
					if(tail)
						message_pred = STEP_TEXT_OWNER(tail.msg_owner_harm_run)
						message_prey = STEP_TEXT_PREY(tail.msg_prey_harm_run)

					for(var/obj/item/organ/external/I in prey.organs)
						prey.injure(INJURY_BLUNT, calculated_damage, I, pred) // 5 damage min, 26.25 damage max, depending on size & RNG. If they're only stepped on once, the damage will (probably not...) heal over time.
					prey.drip(prey.blood_share(0.1))
					add_attack_logs(pred, prey, "Crushed underfoot (run, about [calculated_damage] damage)")
		else
			switch(stance)
				if(I_DISARM)
					message_pred = "You firmly push your foot down on [prey], painfully but harmlessly pinning them to the ground!"
					message_prey = "[pred] firmly pushes their foot down on you, quite painfully but harmlessly pinning you to the ground!"
					if(tail)
						message_pred = STEP_TEXT_OWNER(tail.msg_owner_disarm_walk)
						message_prey = STEP_TEXT_PREY(tail.msg_prey_disarm_walk)
					add_attack_logs(pred, prey, "Pinned underfoot (walk, about [damage] halloss)")
					tmob.status_at_least(STAT_WEAKENED, 2) //Removed halloss because it was being abused
				if(I_HURT)
					message_pred = "You methodically place your foot down upon [prey]'s body, slowly applying pressure, crushing them against the floor below!"
					message_prey = "[pred] methodically places their foot upon your body, slowly applying pressure, crushing you against the floor below!"
					if(tail)
						message_pred = STEP_TEXT_OWNER(tail.msg_owner_harm_walk)
						message_prey = STEP_TEXT_PREY(tail.msg_prey_harm_walk)
					// Multiplies the above damage by 3.5. This means a min of 1.75 damage, or a max of 9.1875. damage to each limb, depending on size and RNG.
					calculated_damage *= 3.5
					for(var/obj/item/organ/I in prey.organs)
						prey.injure(INJURY_BLUNT, calculated_damage, I, pred)
					prey.drip(prey.blood_share(3))
					add_attack_logs(pred, prey, "Crushed underfoot (walk, about [calculated_damage] damage)")

		to_chat(pred, span_danger("[message_pred]"))
		to_chat(prey, span_danger("[message_prey]"))
		return TRUE

#undef STEP_TEXT_OWNER
#undef STEP_TEXT_PREY
