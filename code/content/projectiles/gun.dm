/*
	Defines a firing mode for a gun.

	A firemode is created from a list of fire mode settings. Each setting modifies the value of the gun var with the same name.
	If the fire mode value for a setting is null, it will be replaced with the initial value of that gun's variable when the firemode is created.
	Obviously not compatible with variables that take a null value. If a setting is not present, then the corresponding var will not be modified.
*/
/datum/firemode
	var/name = "default" as text
	var/list/settings //: list(text = num|path|text|null|list(num))

/datum/firemode/New(obj/item/gun/gun, list/properties = null)
	..()
	if(!properties) return

	for(var/propname in properties)
		var/propvalue = properties[propname]

		if(propname == "mode_name")
			var/mode_name = text_or_null(propvalue)
			name = mode_name
		if(isnull(propvalue))
			LAZYSET(settings, propname, gun.get_var_by_name(propname)) //better than initial() as it handles list vars like burst_accuracy
		else
			LAZYSET(settings, propname, propvalue)

/datum/firemode/proc/apply_to(obj/item/gun/gun) as null
	for(var/propname in settings)
		var/propvalue = LAZYACCESS(settings, propname)
		if(gun.get_var_by_name(propname) == propvalue)
			continue
		gun.set_var_by_name(propname, propvalue)
		tracked_changed(gun, propname) // a setting the gun tracks (modifystate, charge_cost) redraws what reads it

//Parent gun type. Guns are weapons that can be aimed at mobs and act over a distance
/obj/item/gun
	name = "gun"
	desc = "Its a gun. It's pretty terrible, though."
	icon = 'icons/obj/gun.dmi'
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_guns.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_guns.dmi',
		)
	icon_state = "detective"
	item_state = "gun"
	w_class = ITEMSIZE_NORMAL

	var/automatic = 0 as num	//If set, holding LMB sustains fire: the trigger is re-pulled
						//at fire_delay cadence until released. Each pull respects the
						//current firemode (so a burst gun fires repeated bursts). See autofire.dm.
	var/burst = 1 as num
	var/fire_delay = 6 as num|null 	//delay after shooting before the gun can be used again
	var/burst_delay = 2 as num	//delay between shots, if firing in bursts
	var/move_delay = 1 as num
	var/fire_sound = null /* This is handled by projectile.dm's fire_sound var now, but you can override the projectile's fire_sound with this one if you want to. */ //: /file|text|null
	var/fire_sound_text = "gunshot" as text
	var/fire_anim = null //: text|null
	var/recoil = 0 as num|null		//screen shake
	var/silenced = 0 as num
	var/muzzle_flash = 3 as num
	var/accuracy = 0 as num   //Accuracy is measured in percents. +15 accuracy means that everything is effectively one tile closer for the purpose of miss chance, -15 means the opposite. launchers are not supported, at the moment.
	var/scoped_accuracy = null as num|null
	/// allows for different accuracies for each shot in a burst. Applied on top of accuracy. Null means 0 for every shot.
	var/list/burst_accuracy //: list(num)
	/// Per-shot dispersion in a burst. Null means 0 for every shot.
	var/list/dispersion //: list(num)
	var/mode_name = null as text|null
	var/projectile_type = /obj/item/projectile /* On ballistics, only used to check for the cham gun */ //: path /obj/item/projectile|null

	var/wielded_item_state as text|null
	var/one_handed_penalty = 0 as num // Penalty applied if someone fires a two-handed gun with one hand.
	var/tmp/datum/auto_target
	var/shooting = 0 as num
	var/next_fire_time = 0 as num

	var/sel_mode = 1 as num //index of the currently selected mode
	var/list/firemodes //: list(/datum/firemode|list(text = num|path|text|null))

	var/reload_time = 1 as num		//Base reload time in seconds

	//aiming system stuff
	var/multi_aim = 0 as num //Used to determine if you can target multiple people.
	var/tmp/mob/living/last_moved_mob	//Used to fire faster at more than one person.
	var/tmp/told_cant_shoot = 0 as num //So that it doesn't spam them with the fact they cannot hit them.
	var/tmp/lock_time = -100 as num

	var/dna_lock = 0 as num				//whether or not the gun is locked to dna
	var/obj/item/dnalockingchip/attached_lock

	var/recoil_mode = 1 as num // If the gun will hurt micros if shot or not. Disabled on Virgo, used downstream. // Enabled
	var/mounted_gun = 0 as num				//If the gun is mounted within a rigsuit or elsewhere. This makes it so the gun can be shot even if it's loc != a mob

	var/charge_sections = 4 as num
	var/shaded_charge = FALSE as num
	var/ammo_x_offset = 2 as num
	var/ammo_y_offset = 0 as num
	var/can_flashlight = FALSE as num
	var/gun_light = FALSE as num
	var/light_state = "flight" as text
	var/light_brightness = 4 as num
	var/flight_x_offset = 0 as num
	var/flight_y_offset = 0 as num

	///Var for attack_self chain
	var/special_handling = FALSE as num

	// Firemode selector datum (see gun_datums.dm).  A thin API over the gun's
	// own firemodes list / sel_mode index.
	var/datum/gun_firemode_selector/firemode_selector = null

CAPABILITIES(/obj/item/gun)
	configure(movable_motion(throw_range = 5, throw_speed = 4))
	configure(item_handling(zoom_name = "scope"))
	configure(item_handling(preserve = 1))
	setup(PROC_REF(item_gun_setup))
	configure(item_worn(slots = SLOT_BELT|SLOT_HOLSTER))
	configure(item_thrown(force = 5))
	configure(item_combat(force = 5, attack_verbs = list("struck", "hit", "bashed")))
	configure(item_sounds(drop = SFX_ITEMS_DROP_GUN, pickup = SFX_ITEMS_PICKUP_GUN))
	owns_many(nameof(firemodes), starts = PROC_REF(starting_firemodes))
	owns_one(nameof(firemode_selector), starts = /datum/gun_firemode_selector)
	drag_onto(PROC_REF(drag_to_hand_input))
	emag(then(PROC_REF(on_emag)), repeatable = TRUE, powered = FALSE)
	op("gun_item", item(/obj/item), label("Fit"), then(PROC_REF(gun_item)))
	op("suicide", ai(), wait(4 SECONDS), on_interrupt(PROC_REF(suicide_reconsidered)), then(PROC_REF(suicide_trigger)))
	op("gun_self", in_hand(), label("Operate"), then(PROC_REF(gun_self)))
	op("gun_verb_give_dna", menu(inspect_only = TRUE), label("Give DNA"), needs(carried(), req(PROC_REF(pred_has_dna_lock_holds))), then(PROC_REF(gun_verb_give_dna)))
	op("gun_verb_remove_dna", menu(inspect_only = TRUE), label("Remove DNA"), needs(carried(), req(PROC_REF(pred_has_dna_lock_holds))), then(PROC_REF(gun_verb_remove_dna)))
	op("gun_verb_allow_dna", menu(inspect_only = TRUE), label("Toggle DNA Samples Allowance"), needs(carried(), req(PROC_REF(pred_has_dna_lock_holds))), then(PROC_REF(gun_verb_allow_dna)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_PART + 1), label("Remove the DNA lock"), needs(req(PROC_REF(lock_refusal))),
		begins(PROC_REF(lock_removal_begins)), plays(SFX_ITEMS_SCREWDRIVER, at_start = TRUE), wait(2.5 SECONDS), then(PROC_REF(lock_removed)))
	owns_one(nameof(attached_lock), starts = when(nameof(dna_lock), /obj/item/dnalockingchip), on_destroy = ON_DESTROY_CONTAINED)
	ref_one(nameof(auto_target))
	ref_one(nameof(last_moved_mob))

MSG_DEF_SELF(gun/no_dna_lock, "it has no DNA lock")

/// The gun's firemodes: one /datum/firemode per settings row the gun (or a map edit) put in `firemodes`.
/obj/item/gun/proc/starting_firemodes(list/settings) as /list /*returns: list(/datum/firemode)*/
	. = list()
	for(var/i in 1 to length(settings))
		. += new /datum/firemode(src, settings[i])

/obj/item/gun/item_ctrl_click(mob/user)
	if(can_flashlight && ishuman(user) && loc == user && !user.incapacitated(INCAPACITATION_ALL))
		toggle_flashlight()
	else
		return ..()

/obj/item/gun/proc/toggle_flashlight() as null
	if(gun_light)
		set_glow(src, GLOW(0, null, null))
		gun_light = FALSE
	else
		set_glow(src, GLOW(light_brightness, null, null))
		gun_light = TRUE

	play_sfx(src, SFX_MACHINES_BUTTON, volume = 25, vary = FALSE)

/obj/item/gun/proc/item_gun_setup() as null
	if(isnull(scoped_accuracy))
		scoped_accuracy = accuracy

	if(sel_mode <= length(firemodes))
		var/datum/firemode/new_mode = LAZYACCESS(firemodes, sel_mode)
		new_mode.apply_to(src)

	// Initialise the firemode selector.


/obj/item/gun/update_twohanding()
	if(one_handed_penalty)
		var/atom/current_location = loc
		if(istype(current_location, /mob/living))
			var/mob/living/M = current_location
			if(M.can_wield_item(src) && src.is_held_twohanded(M))
				name = "[initial(name)] (wielded)"
			else
				name = initial(name)
		else
			name = initial(name)
	..()

/obj/item/gun/update_held_icon()
	if(wielded_item_state)
		var/mob/living/M = loc
		if(istype(M))
			if(M.can_wield_item(src) && src.is_held_twohanded(M))
				set_item_state_slots_at(slot_l_hand_str, wielded_item_state)
				set_item_state_slots_at(slot_r_hand_str, wielded_item_state)
			else
				set_item_state_slots_at(slot_l_hand_str, initial(item_state))
				set_item_state_slots_at(slot_r_hand_str, initial(item_state))
	..()

//Checks whether a given mob can use the gun
//Any checks that shouldn't result in handle_click_empty() being called if they fail should go here.
//Otherwise, if you want handle_click_empty() to be called, check in consume_next_projectile() and return null there.
/obj/item/gun/proc/special_check(mob/user) as num

	if(!isliving(user))
		return FALSE
	if(!user.IsAdvancedToolUser())
		return FALSE
	if(isanimal(user))
		var/mob/living/simple_mob/S = user
		if(!S.IsHumanoidToolUser(src))
			return FALSE

	var/mob/living/M = user
	if(istype(M))
		if(M.has_body_effect(/datum/body_effect/underwater_stealth))
			to_chat(user, span_warning("You cannot use guns whilst hiding underwater!"))
			return FALSE
		else if(M.has_body_effect(/datum/body_effect/phased_out))
			to_chat(user, span_warning("You cannot use guns whilst incorporeal!"))
			return FALSE
		else if(M.has_body_effect(/datum/body_effect/rednet))
			to_chat(user, span_warning("Your gun refuses to fire!"))
			return FALSE
		else if(M.has_body_effect(/datum/body_effect/trait/thickdigits))
			to_chat(user, span_warning("Your hands can't pull the trigger!!"))
			return FALSE
		else if(M.has_body_effect(/datum/body_effect/shield_projection/melee_focus))
			to_chat(user, span_warning("The shield projection around you prevents you from using anything but melee!!"))
			return FALSE
	if(dna_lock && attached_lock.stored_dna)
		if(!authorized_user(user))
			if(attached_lock.safety_level == 0)
				to_chat(M, span_danger("\The [src] buzzes in dissapointment and displays an invalid DNA symbol."), type = MESSAGE_TYPE_WARNING)
				return FALSE
			if(!attached_lock.exploding)
				if(attached_lock.safety_level == 1)
					to_chat(M, span_danger("\The [src] hisses in dissapointment."), type = MESSAGE_TYPE_WARNING)
					visible_message(span_game(span_say(span_name("\The [src]") + " announces, \"Self-destruct occurring in ten seconds.\"")), span_game(span_say(span_name("\The [src]") + " announces, \"Self-destruct occurring in ten seconds.\"")))
					attached_lock.exploding = 1
					after(src, 10 SECONDS, PROC_REF(lock_explosion))
					return FALSE
	if(M.has_mutation(HULK))
		to_chat(M, span_danger("Your fingers are much too large for the trigger guard!"), type = MESSAGE_TYPE_WARNING)
		return FALSE
	if(CLUMSY_HARM_CHANCE(M)) //Clumsy handling
		var/obj/P = consume_next_projectile(user)
		if(P)
			if(process_projectile(P, user, user, pick(BP_L_FOOT, BP_R_FOOT)))
				handle_post_fire(user, user)
				act_message(user, src, MSG_SELF(span_danger("You shoot yourself in the foot with %T%!")), \
					MSG_OTHERS(span_danger("%U% shoots %THEMSELVES% in the foot with %T%!")))
				M.drop_item()
		else
			handle_click_empty(user)
		return FALSE
	return TRUE

/obj/item/gun/proc/lock_explosion() as null
	explosion(src, 0, 0, 3, 4)
	expire(1)

/obj/item/gun/afterattack(atom/A, mob/living/user, adjacent as num, params as text, stance = I_HURT as text)
	if(adjacent) return //A is adjacent, is the user, or is on the user's person

	if(!user.aiming)
		rel_set(user, nameof(user.aiming), new /obj/aiming_overlay(user))

	if(user && user.client && user.aiming && user.aiming.active && user.aiming.aiming_at != A)
		PreFire(A,user,params) //They're using the new gun system, locate what they're aiming at.
		return

	if(user && stance == I_HELP) //regardless of what happens, refuse to shoot out of combat mode
		to_chat(user, span_warning("You refrain from firing your [src] as you are out of combat mode."))
		return

	else
		Fire(A, user, params, 0, 0, stance) //Otherwise, fire normally.
		return

/*	//Commented out for quality control and testing
	if(automatic == 1)//Are we are going to be using automatic shooting
			//We check to make sure they can fire
		if(!special_check(user))
			return
		if(auto_target)//If they already have one then update it
			auto_target.loc = get_turf(A)
			auto_target.delay_del = 1//And reset the del so its like they got a new one and doesnt instantly vanish
			to_chat(user, span_notice("You ready \the [src]!  Click and drag the target around to shoot."))
		else//Otherwise just make a new one
			rel_set(src, nameof(auto_target), new/atom/movable/screen/auto_target(get_turf(A), src))
			act_message(user, src, others = span_danger("%U% readies %T%!"))
			play_sfx(src, SFX_WEAPONS_TARGETON)
			to_chat(user, span_notice("You ready \the [src]!  Click and drag the target around to shoot."))
			return
	Fire(A,user,params) //Otherwise, fire normally.
*/

/// Does this gun harm no one it is fired at, so its holder may fire it at themselves in any stance (a size gun, a medigun)? A gun that does harm is fired at
/// its holder only in combat mode.
/obj/item/gun/proc/self_fire_safe() as num
	return FALSE

/obj/item/gun/attack(mob/living/A, mob/living/user, target_zone as text, attack_modifier as num, stance = I_HURT as text)
	if (A == user && hud_of(user)?.zone_sel?.selecting == O_MOUTH && !mouthshoot)
		handle_suicide(user)
		return ITEM_INTERACT_SUCCESS
	else if(stance != I_HURT && self_fire_safe())
		// A gun that harms no one (a size gun, a medigun) fires at whoever is clicked, its holder included, in any stance.
		Fire(A, user, null, 1, 0, stance)
		return ITEM_INTERACT_SUCCESS
	else if(A == user && stance != I_HURT)
		// A gun that does harm is fired at its holder only in combat mode: say so, so the click is never just dropped.
		to_chat(user, span_warning("You refrain from pointing \the [src] at yourself out of combat mode."))
		log_input("Input: [key_name(user)] clicked themselves with [src] ([type]) out of combat mode: refused, the gun is not safe to fire at its holder.")
		return ITEM_INTERACT_SUCCESS
	else if(stance == I_HURT) //point blank shooting
		if(user && user.client && user.aiming && user.aiming.active && user.aiming.aiming_at != A && A != user)
			PreFire(A,user) //They're using the new gun system, locate what they're aiming at.
			return ITEM_INTERACT_SUCCESS
		else
			Fire(A, user, null, 1, 0, stance)
			return ITEM_INTERACT_SUCCESS
	else
		return ..() //Pistolwhippin'

/**
 * Old attackby. OP_OK uses the item up (no afterattack), OP_PASS handled it but afterattack
 * follows, OP_DECLINE falls through to the base item's attackby (as the old ..() did).
 * A gun type overrides this and calls ..(A) the way the old attackby chain did.
 */
/obj/item/gun/proc/gun_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	if(istype(held, /obj/item/dnalockingchip))
		. = OP_PASS
		if(dna_lock)
			to_chat(user, span_notice("\The [src] already has a [attached_lock]."))
			return
		to_chat(user, span_notice("You insert \the [held] into \the [src]."))
		if(!move_into(src, nameof(src.attached_lock), held, user))
			return
		set_dna_lock(TRUE)
		return

	return OP_DECLINE

/// The DNA lock comes off only a gun that has one its controller does not hold.
/obj/item/gun/proc/lock_refusal(datum/act/op/A) as text
	if(!read_once(dna_lock) || !read_once(attached_lock) || read_once(attached_lock.controller_lock))
		return "\the [src] is not accepting modifications at this time"

/obj/item/gun/proc/lock_removal_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You begin removing \the [attached_lock] from \the [src].")

/// After 2.5 seconds with the screwdriver, the lock comes off into the hand.
/obj/item/gun/proc/lock_removed(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("You remove \the [attached_lock] from \the [src]."))
	user.put_in_hands(attached_lock)
	set_dna_lock(FALSE)
	rel_take(src, nameof(attached_lock))
	return OP_OK

/obj/item/gun/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	if(dna_lock && attached_lock.controller_lock)
		to_chat(user, span_notice("You short circuit the internal locking mechanisms of \the [src]!"))
		attached_lock.controller_dna = null
		attached_lock.controller_lock = 0
		attached_lock.stored_dna = list()
		return OP_OK
	return OP_DECLINE

/// `stance` is the firer's stance from the input that pulled the trigger (I_HURT for machines, AI and reflex shots).
/obj/item/gun/proc/Fire(atom/target, mob/living/user, clickparams as text, pointblank=0 as num, reflex=0 as num, stance = I_HURT as text) as null
	if(!user || !target)
		return
	if(target.z != user.z)
		return

	add_fingerprint(user)

	user.break_cloak()

	if(!special_check(user))
		return

	if(!COOLDOWN_FINISHED(src, next_fire_time))
		if (world.time % 3) //to prevent spam
			to_chat(user, span_warning("[src] is not ready to fire again!"))
		return

	var/shoot_time = (burst - 1)* burst_delay

	COOLDOWN_START(src, next_fire_time, shoot_time)
	handle_gunfire(target, user, clickparams, pointblank, reflex, 1, FALSE, stance)

/// What a shot does to a firer that is too small for the gun (effective size 0.6 or less: a micro, or a Teshari): they drop it, and a ballistic gun hurts them.
/obj/item/gun/proc/apply_micro_recoil(mob/living/carbon/micro) as null
	var/mysize = micro.get_effective_size(TRUE)
	if(recoil_mode > 0 && mysize <= 0.60)
		micro.status_at_least(STAT_WEAKENED, 1*recoil_mode)
		if(!istype(src,/obj/item/gun/energy))
			micro.injure(INJURY_BLUNT, (5-mysize*4)*recoil_mode, null, src)
			to_chat(micro, span_danger("You're so tiny that you drop the gun and hurt yourself from the recoil!"), type = MESSAGE_TYPE_WARNING)
		else
			to_chat(micro, span_danger("You're so tiny that the pull of the trigger causes you to drop the gun!"), type = MESSAGE_TYPE_WARNING)

/obj/item/gun/proc/handle_gunfire(atom/target, mob/living/user, clickparams as text, pointblank=0 as num, reflex=0 as num, ticker as num, recursive = FALSE as num, stance = I_HURT as text) as null
	PRIVATE_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	if(ticker > burst)
		return //we're done here
	if(!ismob(loc) && !mounted_gun) //We've been dropped and we are NOT a mounted gun.
		return
	if(QDELETED(user) || user.stat) //We've been KO'd or have died. No shooting while dead.
		return
	if(ticker >= 250) //If you go too far above this, your game will kick you and force you to reconnect. This is already EXTREMELY leninent.
		return //In testing, I reached 937 bullets out of 1000 being fired with a delay  of 0.1 before being kicked.
	var/held_twohanded = (user.can_wield_item(src) && is_held_twohanded(user))

	//actually attempt to shoot
	var/turf/targloc = get_turf(target) //cache this in case target gets deleted during shooting, e.g. if it was a securitron that got destroyed.

	//update timing
	if(recursive)
		user.setClickCooldown(DEFAULT_QUICK_COOLDOWN)
		COOLDOWN_START(src, next_fire_time, fire_delay)
		if(muzzle_flash)
			if(gun_light)
				set_glow(src, GLOW(light_brightness, null, null))
			else
				set_glow(src, GLOW(0, null, null))

	if(ticker <= burst)
		var/obj/projectile = consume_next_projectile(user)
		if(!projectile) //click, out of bullets
			handle_click_empty(user)
			return

		else
			if(ticker == 1) // So one burst only makes one message and not 3+ messages.
				handle_firing_text(user, target, pointblank, reflex)

			process_accuracy(projectile, user, target, ticker, held_twohanded)

			if(istype(projectile, /obj/item/projectile))
				var/obj/item/projectile/fired = projectile
				fired.receive_firer_stance(stance)

			if(pointblank)
				process_point_blank(projectile, user, target)

			if(process_projectile(projectile, user, target, hud_of(user)?.zone_sel?.selecting, clickparams))
				handle_post_fire(user, target, pointblank, reflex)

			// We do this down here, so we don't get the message if we fire an empty gun.
			if(user.item_is_in_hands(src) && user.hands_are_full())
				if(one_handed_penalty >= 20)
					to_chat(user, span_warning("You struggle to keep \the [src] pointed at the correct position with just one hand!"))

			if(!STATE_PEEK(src, item_misc, zoom)) //If we're not zoomed, reset our accuracy to our initial accuracy.
				accuracy = initial(accuracy) //Reset our accuracy
			note_shot()
			user.hud_used?.update_ammo_hud(user, src)
			user.setClickCooldown(DEFAULT_QUICK_COOLDOWN)

			if(recoil_mode && iscarbon(user))
				apply_micro_recoil(user)

			if(!(target && target.loc))
				target = targloc
				pointblank = 0

			if(ticker < burst)
				after(src, burst_delay, PROC_REF(handle_gunfire), with = list(target, user, clickparams, pointblank, reflex, ++ticker, TRUE, stance), keeps_dead = TRUE)
				return

			if(ticker == burst)
				COOLDOWN_START(src, next_fire_time, fire_delay)
				if(muzzle_flash)
					if(gun_light)
						after(src, burst_delay, PROC_REF(muzzle_glow), with = list(light_brightness))
					else
						after(src, burst_delay, PROC_REF(muzzle_glow), with = list(0))

// Similar to the above proc, but does not require a user, which is ideal for things like turrets.
/obj/item/gun/proc/Fire_userless(atom/target) as null
	if(!target)
		return

	if(!COOLDOWN_FINISHED(src, next_fire_time))
		return

	var/shoot_time = (burst - 1)* burst_delay
	COOLDOWN_START(src, next_fire_time, shoot_time)
	handle_userless_gunfire(target, 1, FALSE)

// This is horrible. I tried to keep the old way it had because if I try to use the fancy procs above like handle_post_fire, it expects a user.
// Which this doesn't have. It's ugly but whatever. This is used in literally one place (sawn off shotguns) and should honestly just be axed.
/obj/item/gun/proc/handle_userless_gunfire(atom/target, ticker as num, recursive = FALSE as num) as null
	PRIVATE_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	if(ticker > burst)
		return //we're done here

	//actually attempt to shoot
	var/turf/targloc = get_turf(target) //cache this in case target gets deleted during shooting, e.g. if it was a securitron that got destroyed.

	//update timing
	if(recursive)
		COOLDOWN_START(src, next_fire_time, fire_delay)
		if(muzzle_flash)
			set_glow(src, GLOW(0, null, null))

	if(ticker <= burst)
		var/obj/item/projectile/P = consume_next_projectile()
		if(!P) //click, out of bullets
			handle_click_empty()
			return

		else
			apply_burst_accuracy(P, ticker)

			P.shot_from = src.name
			P.silenced |= silenced // A silent bullet (e.g., BBs) can be fired quietly from any gun.

			P.old_style_target(target)
			P.fire()

			accuracy = initial(accuracy)
			note_shot()

			play_fire_sound()

			if(muzzle_flash)
				set_glow(src, GLOW(muzzle_flash, null, null))

			if(!(target && target.loc))
				target = targloc

			if(ticker < burst)
				// Bug fix: was incorrectly calling handle_gunfire (which requires a user arg);
				// userless firing loop must recurse into handle_userless_gunfire.
				after(src, burst_delay, PROC_REF(handle_userless_gunfire), with = list(target, ++ticker, TRUE), keeps_dead = TRUE)

	add_attack_logs(src,target,"Fired [src.name] (Unmanned)")

//obtains the next projectile to fire
/obj/item/gun/proc/consume_next_projectile(mob/user) as /obj/item
	return null

//used by aiming code
/obj/item/gun/proc/can_hit(atom/target as mob, mob/living/user as mob) as num
	if(!special_check(user))
		return 2
	//just assume we can shoot through glass and stuff. No big deal, the player can just choose to not target someone
	//on the other side of a window if it makes a difference. Or if they run behind a window, too bad.
	if(target in check_trajectory(target, user))
		return 1 // Magic numbers are fun.

//called if there was no projectile to shoot
/obj/item/gun/proc/handle_click_empty(mob/user) as null
	if (user)
		act_message(user, null, MSG_SELF(span_danger("*click*")), MSG_OTHERS("*click click*"), chat_type = MESSAGE_TYPE_WARNING)
		user.hud_used?.update_ammo_hud(user, src)
		// Running dry ends any held-trigger autofire immediately, so a dropped
		// magazine turns into one click instead of a stream of them.
		if(istype(user, /mob/living))
			var/mob/living/L = user
			L.stop_autofire()
	else
		src.visible_message("*click click*")
	play_sfx(src, SFX_WEAPONS_EMPTY, 2)

// Called when the user is about to fire.
// Moved from handle_post_fire() because if using a laser, the message for when someone got shot would show up before the firing message.
/obj/item/gun/proc/handle_firing_text(mob/user, atom/target, pointblank = FALSE as num, reflex = FALSE as num) as null
	if(silenced)
		to_chat(user, span_warning("You fire \the [src][pointblank ? " point blank at \the [target]":""][reflex ? " by reflex":""]"))
		for(var/mob/living/L in exterior_oview(2,user))
			if(L.stat)
				continue
			if(L.blinded)
				to_chat(L, "You hear a [fire_sound_text]!")
				continue
			to_chat(L, 	span_danger("\The [user] fires \the [src][pointblank ? " point blank at \the [target]":""][reflex ? " by reflex":""]!"))
	else
		act_message(user, src, MSG_SELF(span_warning("You fire %T%[pointblank ? " point blank at \the [target]":""][reflex ? " by reflex":""]!")), \
			MSG_OTHERS(span_danger("%U% fires %T%[pointblank ? " point blank at \the [target]":""][reflex ? " by reflex":""]!")), \
			MSG_BLIND("You hear a [fire_sound_text]!"))

	add_attack_logs(user, target, "Fired gun '[src.name]' ([reflex ? "REFLEX" : "MANUAL"])")

//called after successfully firing
/obj/item/gun/proc/handle_post_fire(mob/user, atom/target, pointblank=0 as num, reflex=0 as num) as null
	if(fire_anim)
		flick(fire_anim, src)

	if(muzzle_flash)
		set_glow(src, GLOW(muzzle_flash, null, null))

	if(one_handed_penalty)
		if(!src.is_held_twohanded(user))
			switch(one_handed_penalty)
				if(1 to 15)
					if(prob(50)) //don't need to tell them every single time
						to_chat(user, span_warning("Your aim wavers slightly."))
				if(16 to 30)
					to_chat(user, span_warning("Your aim wavers as you fire \the [src] with just one hand."))
				if(31 to 45)
					to_chat(user, span_warning("You have trouble keeping \the [src] on target with just one hand."))
				if(46 to INFINITY)
					to_chat(user, span_warning("You struggle to keep \the [src] on target with just one hand!"))
		else if(!user.can_wield_item(src))
			switch(one_handed_penalty)
				if(1 to 15)
					if(prob(50)) //don't need to tell them every single time
						to_chat(user, span_warning("Your aim wavers slightly."))
				if(16 to 30)
					to_chat(user, span_warning("Your aim wavers as you try to hold \the [src] steady."))
				if(31 to 45)
					to_chat(user, span_warning("You have trouble holding \the [src] steady."))
				if(46 to INFINITY)
					to_chat(user, span_warning("You struggle to hold \the [src] steady!"))

	if(recoil)
		shake_camera(user, recoil+1, recoil)

/obj/item/gun/proc/process_point_blank(obj/projectile, mob/user, atom/target) as null
	if(!istype(projectile, /obj/item/projectile))
		return //default behaviour only applies to true projectiles
	var/obj/item/projectile/P = projectile

	//default point blank multiplier
	var/damage_mult = 1.3

	//determine multiplier due to the target being grabbed
	if(ismob(target))
		var/mob/M = target
		if(LAZYLEN(M?.grabbed_by_list()))
			var/grabstate = 0
			for(var/obj/item/grab/G in M?.grabbed_by_list())
				grabstate = max(grabstate, G.state)
			if(grabstate >= GRAB_NECK)
				damage_mult = 2.5
			else if(grabstate >= GRAB_AGGRESSIVE)
				damage_mult = 1.5
	P.agony *= damage_mult
	P.damage *= damage_mult

/// Both aimed and unattended shots repeat the last entry of each burst profile.
/obj/item/gun/proc/apply_burst_accuracy(obj/item/projectile/P, shot as num, one_handed = FALSE as num) as null
	var/acc_index = min(shot, length(burst_accuracy))
	var/disp_index = min(shot, length(dispersion))
	var/acc_mod = acc_index > 0 ? (burst_accuracy[acc_index] || 0) : 0
	var/disp_mod = disp_index > 0 ? (dispersion[disp_index] || 0) : 0
	if(one_handed && one_handed_penalty)
		acc_mod -= CEILING(one_handed_penalty/2, 1)
		disp_mod += one_handed_penalty*0.5
	P.accuracy = accuracy + acc_mod
	P.dispersion = disp_mod

/obj/item/gun/proc/process_accuracy(obj/projectile, mob/living/user, atom/target, burst as num, held_twohanded as num) as null
	if(!istype(projectile, /obj/item/projectile))
		return //default behaviour only applies to true projectiles
	var/obj/item/projectile/P = projectile

	apply_burst_accuracy(P, burst, !held_twohanded)

	P.accuracy -= user.get_accuracy_penalty()

	// Body factors make it harder or easier to hit things.
	P.accuracy += user.accuracy
	var/dispersion_shift = user.dispersion
	if(dispersion_shift)
		P.dispersion = max(P.dispersion + dispersion_shift, 0)

	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		if(H.species)
			P.accuracy += H.species.gun_accuracy_mod
			P.dispersion = max(P.dispersion + H.species.gun_accuracy_dispersion_mod, 0)
		if(H.status_units(STAT_FEAR) > 30)
			P.accuracy -= 35

//does the actual launching of the projectile
/// A projectile about to leave a gun learns the stance its firer pulled the trigger in. Most ignore it.
/obj/item/projectile/proc/receive_firer_stance(stance as text) as null
	return

/obj/item/gun/proc/process_projectile(obj/projectile, mob/user, atom/target, target_zone as text, params=null as text) as num
	if(!istype(projectile, /obj/item/projectile))
		return FALSE //default behaviour only applies to true projectiles
	var/obj/item/projectile/P = projectile

	//shooting while in shock
	var/forcespread
	if(istype(user, /mob/living/carbon))
		var/mob/living/carbon/mob = user
		if(mob.shock_stage > 120)
			forcespread = rand(50, 50)
		else if(mob.shock_stage > 70)
			forcespread = rand(-25, 25)
	var/launched = !P.launch_from_gun(target, target_zone, user, params, null, forcespread, src)

	if(launched)
		play_fire_sound(user, P)

	return launched

/obj/item/gun/proc/play_fire_sound(mob/user, obj/item/projectile/P) as null
	var/shot_sound = fire_sound

	if(!shot_sound && istype(P) && P.fire_sound) // If the gun didn't have a fire_sound, but the projectile exists, and has a sound...
		shot_sound = P.fire_sound
	if(!shot_sound) // If there's still no sound...
		return

	if(silenced)
		playsound(src, shot_sound, 10, 1)
	else
		playsound(src, shot_sound, 50, 1)

//Suicide handling.
/obj/item/gun/var/mouthshoot = 0 as num //To stop people from suiciding twice... >.>

/obj/item/gun/proc/handle_suicide(mob/living/user) as null
	if(!ishuman(user))
		return
	var/mob/living/carbon/human/M = user

	mouthshoot = 1
	act_message(user, M, others = span_red("%U% sticks their gun in their mouth, ready to pull the trigger..."))
	perform_op(M, src, "suicide", null, ORIGIN_SYSTEM, AUTH_PHYSICAL)

/obj/item/gun/proc/suicide_reconsidered(datum/act/op/A) as null
	var/mob/living/carbon/human/M = A.actor
	M?.visible_message(span_blue("[M] decided life was worth living"))
	mouthshoot = 0

/obj/item/gun/proc/suicide_trigger(datum/act/op/A) as null
	var/mob/living/carbon/human/M = A.actor
	var/mob/living/user = M
	var/obj/item/projectile/in_chamber = consume_next_projectile(user)
	if (istype(in_chamber))
		act_message(user, null, others = span_warning("%U% pulls the trigger."))
		play_fire_sound(M, in_chamber)
		if(istype(in_chamber, /obj/item/projectile/beam/lasertag))
			user.show_message(span_warning("You feel rather silly, trying to commit suicide with a toy."))

		else
			in_chamber.on_hit(M)
			var/suicide_kind = combat_of(in_chamber).injury_kind == INJURY_BLUNT ? INJURY_PIERCE : combat_of(in_chamber).injury_kind
			if(suicide_kind != INJURY_PAIN && !in_chamber.nodamage)
				log_and_message_admins("commited suicide using \a [src]", user)
				user.injure(suicide_kind, in_chamber.damage*2.5, BP_HEAD, src, 0, null, INJURE_PROJECTILE)
				user.death()
			else if(suicide_kind == INJURY_PAIN)
				to_chat(user, span_notice("Ow..."))
				user.apply_effect(110,AGONY,0)
		spent(in_chamber, M)
		mouthshoot = 0
		return
	else
		handle_click_empty(user)
		mouthshoot = 0
		return

/// Use the same declared requirements and feedback for an action button as the interaction menu.
/// The scope button: runs the gun's scope menu op (`key`) as the user's own choice.
/obj/item/gun/proc/perform_scope_interaction(mob/user, key as text) as num
	var/datum/op_result/result = perform_op(user, src, key, user?.get_active_hand(), ORIGIN_MENU, AUTH_PHYSICAL)
	return result?.outcome == ACT_COMMITTED

/obj/item/gun/proc/toggle_scope(zoom_amount=2.0 as num, mob/living/user) as null
	//looking through a scope limits your periphereal vision
	//still, increase the view size by a tiny amount so that sniping isn't too restricted to NSEW
	var/zoom_offset = round(world.view * zoom_amount)
	var/view_size = round(world.view + zoom_amount)
	var/scoped_accuracy_mod = zoom_offset

	zoom(user, zoom_offset, view_size)
	if(STATE_PEEK(src, item_misc, zoom))
		accuracy = scoped_accuracy + scoped_accuracy_mod
		if(recoil)
			recoil = round(recoil*zoom_amount+1) //recoil is worse when looking through a scope

//make sure accuracy and recoil are reset regardless of how the item is unzoomed.
/obj/item/gun/zoom(mob/living/M, tileoffset = 14 as num, viewsize = 9 as num)
	..()
	if(!STATE_PEEK(src, item_misc, zoom))
		accuracy = initial(accuracy)
		recoil = initial(recoil)

/obj/item/gun/examine(mob/user)
	. = ..()
	if(length(firemodes) > 1)
		var/description = firemode_selector ? firemode_selector.describe() : null
		if(!description)
			var/datum/firemode/current_mode = LAZYACCESS(firemodes, sel_mode)
			description = "The fire selector is set to [current_mode.name]."
		. += description

/obj/item/gun/proc/switch_firemodes(mob/user) as /datum/firemode
	if(length(firemodes) <= 1)
		return null

	// Delegate to the selector datum when available; fall back to inline logic
	// so guns that never call Initialize() still work.
	if(firemode_selector)
		return firemode_selector.cycle(user)

	sel_mode++
	if(sel_mode > length(firemodes))
		sel_mode = 1
	var/datum/firemode/new_mode = LAZYACCESS(firemodes, sel_mode)
	new_mode.apply_to(src)
	to_chat(user, span_notice("\The [src] is now set to [new_mode.name]."))
	user.hud_used?.update_ammo_hud(user, src) // TGMC Ammo HUD

	return new_mode

/// Old attack_self (the "gun_self" op, in every stance). `callback` is the projectile gun's re-entry flag (l6_saw). A decline
/// (as the old chain's falsy return) leaves the self-use unhandled. A gun type overrides this and
/// calls ..() the way the old attack_self chain did.
/obj/item/gun/proc/gun_self(datum/act/op/A) as num
	return gun_operate(A)

/// The self-use chain of a gun type (a type overrides this and calls ..() the way the old attack_self chain did).
/obj/item/gun/proc/gun_operate(datum/act/op/A, callback as num) as num
	if(special_handling)
		return OP_DECLINE
	switch_firemodes(A.actor)
	return OP_DECLINE

/* TGMC Ammo HUD Port Begin */
/obj/item/gun
	var/hud_enabled = TRUE as num

/obj/item/gun/proc/has_ammo_counter() as num
	return FALSE

/obj/item/gun/proc/get_ammo_type() /*returns: num|list(path|num)*/
	return FALSE

/obj/item/gun/proc/get_ammo_count() as num
	return FALSE

/obj/item/gun/equipped(mob/living/user, slot as text) // When a gun is equipped to your hands, we'll add the HUD to the user. Pending porting over TGMC guncode where wielding is far more sensible.
	if(slot == SLOT_ID_HAND_L || slot == SLOT_ID_HAND_R)
		user.hud_used?.add_ammo_hud(user, src)
	else
		user.hud_used?.remove_ammo_hud(user, src)

	return ..()

/obj/item/gun/dropped(mob/user, equipping as num, slot as text) // Ditto as above, we remove the HUD. Pending porting TGMC code to clean up this fucking nightmare of spaghetti.
	user.hud_used?.remove_ammo_hud(user, src)

	..()


/// the auto_target this refers to (a relation view: null once it is deleted).
/obj/item/gun/proc/auto_target() as /datum
	return auto_target

/// Used to fire faster at more than one person. (a relation view: null once it is deleted).
/obj/item/gun/proc/last_moved_mob() as /mob/living
	return last_moved_mob

/// Called after each shot; starts the post-fire cooldowns that hold off recharging.
/// Loaded smart magazines wait their own production_delay before forming new rounds.
/obj/item/gun/proc/note_shot() as null
	for(var/obj/item/ammo_magazine/smart/M in contents)
		COOLDOWN_START(M, gun_fired_cooldown, M.production_delay)

/// The gun's light after a burst: `range` 0 is dark (what set_glow(src, GLOW(range, null, null)) did).
/obj/item/gun/proc/muzzle_glow(range) as null
	set_glow(src, GLOW(range, null, null))
