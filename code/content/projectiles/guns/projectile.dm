/obj/item/gun/projectile
	name = "gun"
	desc = "A gun that fires bullets."
	icon_state = "revolver"
	w_class = ITEMSIZE_NORMAL
	recoil = 1
	projectile_type = /obj/item/projectile/bullet/pistol/strong	//Only used for chameleon guns

	var/caliber = ".357" as text		//determines which casings will fit
	var/handle_casings = EJECT_CASINGS as num|null	//determines how spent casings should be handled
	var/load_method = SINGLE_CASING|SPEEDLOADER as num //1 = Single shells, 2 = box or quick loader, 3 = magazine
	var/obj/item/ammo_casing/chambered = null

	reload_time = 1				//Ballistics reload fast, but not instantly

	//For SINGLE_CASING or SPEEDLOADER guns
	var/max_shells = 0 as num			//the number of casings that will fit inside
	var/ammo_type = null		/* the type of ammo that the gun comes preloaded with */ //: path|text|null
	// ALLOW(instance_list): d: guns spawn loaded; the chamber list is indexed everywhere
	var/list/loaded = list() /* stored ammo */ //: list(/obj/item/ammo_casing)

	//For MAGAZINE guns
	var/magazine_type = null	/* the type of magazine that the gun comes preloaded with */ //: path|null
	var/obj/item/ammo_magazine/ammo_magazine = null //stored magazine
	var/allowed_magazines		/* determines list of which magazines will fit in the gun */ //: list(path)|null
	var/auto_eject = 0 as num			//if the magazine should automatically eject itself when empty.
	var/auto_eject_sound = null as text|null
	//TODO generalize ammo icon states for guns
	//var/magazine_states = 0
	//var/list/icon_keys = list()		//keys
	//var/list/ammo_states = list()	//values

	var/random_start_ammo = FALSE as num	//randomize amount of starting ammo

	special_handling = TRUE

	///Var for attack_self chain
	var/special_weapon_handling = FALSE as num

CAPABILITIES(/obj/item/gun/projectile)
	setup(PROC_REF(gun_projectile_setup))
	// chambered names a casing in the gun (loaded) or its magazine (stored_ammo): a relation view.
	ref_one(nameof(chambered))
	owns_many(nameof(loaded), starts = PROC_REF(make_loaded))
	param(nameof(starts_loaded), pos = 1)
	op("gun_hand", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Unload"), then(PROC_REF(gun_hand)))
	// Working the bolt of a manual-chambered gun.
	op("bolt_work", ai(), takes("stance"), wait(0.4 SECONDS), then(PROC_REF(bolt_handle)))
	// Feeding rounds from a handful, one per reload_time, until the gun is full or the handful out.
	op("feed_rounds", ai(), wait(PROC_REF(feed_time), repeats = proc_value(PROC_REF(feed_more)), after_step = PROC_REF(feed_round)), on_interrupt(PROC_REF(feed_ended)), then(PROC_REF(feed_ended)))
	// A round slid into the chamber by hand.
	op("chamber_round", ai(), takes("duration", "message"), wait(PROC_REF(chamber_time)), then(PROC_REF(chamber_round)))
	owns_one(nameof(ammo_magazine), starts = PROC_REF(make_magazine), on_destroy = ON_DESTROY_CONTAINED)

TYPE_TABLE_DECLARE_AS(/obj/item/gun/projectile, projectile_initial_transform, as num, FALSE)

/// Whether the gun starts loaded (its constructor param).
/obj/item/gun/projectile/var/starts_loaded = TRUE as num

/obj/item/gun/projectile/proc/gun_projectile_setup() as null
	if(starts_loaded)
		if(ammo_magazine && (load_method & MAGAZINE))
			// A null whitelist allows every compatible magazine.
			if(allowed_magazines)
				LAZYADD(allowed_magazines, /obj/item/ammo_magazine/smart)
			if(random_start_ammo)
				var/ammo_cut = rand(0,ammo_magazine.max_ammo)
				for(var/i in 1 to min(ammo_cut, length(ammo_magazine.stored_ammo)))
					own_remove(ammo_magazine, nameof(ammo_magazine.stored_ammo), ammo_magazine.stored_ammo[1])

	if(TYPE_TABLE_GET(src, projectile_initial_transform))
		update_transform()

/// The starting rounds (owns_many(starts =)): a full load of loose rounds for a gun loaded by hand, some randomly short.
/obj/item/gun/projectile/proc/make_loaded(current /*: list(/datum|path)|null */) as /list /*returns: list(path = num)*/
	if(!starts_loaded || !ispath(ammo_type) || !(load_method & (SINGLE_CASING|SPEEDLOADER)))
		return
	var/count = max_shells
	if(random_start_ammo)
		count -= rand(0, max_shells)
	if(count > 0)
		. = list()
		.[ammo_type] = count

/// The starting magazine (owns(starts =)) of a gun that takes one.
/obj/item/gun/projectile/proc/make_magazine(current /*: /datum|path|null */) /*returns: path*/
	if(starts_loaded && ispath(magazine_type) && (load_method & MAGAZINE))
		return magazine_type

/obj/item/gun/projectile/consume_next_projectile()
	if(!manual_chamber) // Manual Chambering
		//get the next casing
		if(length(loaded))
			rel_set(src, nameof(chambered), loaded[1]) //load next casing.
			if(handle_casings != HOLD_CASINGS)
				own_take_member(src, nameof(loaded), chambered)
		else if(ammo_magazine && length(ammo_magazine.stored_ammo))
			rel_set(src, nameof(chambered), ammo_magazine.stored_ammo[length(ammo_magazine.stored_ammo)])
			if(handle_casings != HOLD_CASINGS)
				own_take_member(ammo_magazine, nameof(ammo_magazine.stored_ammo), chambered)
	if(manual_chamber && auto_loading_type && CHECK_BITFIELD(auto_loading_type,OPEN_BOLT) && bolt_open)
		chamber_bullet() // Manual Chambering

	var/mob/living/M = loc // TGMC Ammo HUD
	if(istype(M)) // TGMC Ammo HUD
		M?.hud_used?.update_ammo_hud(M, src)

	if (chambered)
		return chambered.BB
	return null

/obj/item/gun/projectile/handle_click_empty()
	..()
	if(!manual_chamber) // Manual Chambering
		process_chambered() // Manual Chambering

/obj/item/gun/projectile/proc/process_chambered() as null
	if (!chambered) return

	// Aurora forensics port, gunpowder residue.
	if(chambered.leaves_residue)
		var/atom/current_location = loc
		if(istype(current_location, /mob/living/carbon/human))
			var/mob/living/carbon/human/H = current_location
			if(!istype(H.get_equipped_item(SLOT_ID_GLOVES), /obj/item/clothing))
				H.add_gunshotresidue(chambered)
			else
				var/obj/item/clothing/G = H.get_equipped_item(SLOT_ID_GLOVES)
				G.add_gunshotresidue(chambered)

	switch(handle_casings)
		if(EJECT_CASINGS) //eject casing onto ground.
			if(chambered.caseless)
				consume(chambered)
				return
			else
				chambered.forceMove(get_turf(src))
				play_sfx(src, SFX_CASING_SOUND)
		if(CYCLE_CASINGS) //cycle the casing back to the end.
			if(ammo_magazine)
				rel_add(ammo_magazine, nameof(ammo_magazine.stored_ammo), chambered)
			else
				rel_add(src, nameof(loaded), chambered)

	if(handle_casings != HOLD_CASINGS)
		rel_clear(src, nameof(chambered))

	var/mob/living/M = loc // TGMC Ammo HUD
	if(istype(M)) // TGMC Ammo HUD
		M?.hud_used?.update_ammo_hud(M, src)

//attempts to unload src. If allow_dump is set to 0, the speedloader unloading method will be disabled
/obj/item/gun/projectile/proc/unload_ammo(mob/user, allow_dump=1 as num) as null
	if(manual_chamber && only_open_load && !bolt_open) // Manual Chambering
		to_chat(user,span_warning("You must open the bolt to load or unload this gun!")) // Manual Chambering
		return // Manual Chambering

	if(ammo_magazine)
		user.put_in_hands(ammo_magazine)
		act_message(user, src, MSG_SELF(span_notice("You remove [ammo_magazine] from %T%.")), MSG_OTHERS("%U% removes [ammo_magazine] from %T%."))
		play_sfx(src, SFX_WEAPONS_EMPTY)
		rel_take(src, nameof(ammo_magazine))
		user.hud_used?.update_ammo_hud(user, src)
	else if(length(loaded))
		//presumably, if it can be speed-loaded, it can be speed-unloaded.
		if(allow_dump && (load_method & SPEEDLOADER))
			var/count = 0
			var/turf/T = get_turf(user)
			if(T)
				for(var/obj/item/ammo_casing/C in loaded)
					C.forceMove(T)
					count++
				rel_take_all(src, nameof(loaded))
			if(count)
				act_message(user, src, MSG_SELF(span_notice("You unload [count] round\s from %T%.")), MSG_OTHERS("%U% unloads %T%."))
		else if(load_method & SINGLE_CASING)
			var/obj/item/ammo_casing/C = own_take_member(src, nameof(loaded), loaded[length(loaded)])
			user.put_in_hands(C)
			act_message(user, src, MSG_SELF(span_notice("You remove \a [C] from %T%.")), MSG_OTHERS("%U% removes \a [C] from %T%."))
		play_sfx(src, SFX_WEAPONS_EMPTY)
		user.hud_used?.update_ammo_hud(user, src)
	else
		to_chat(user, span_warning("[src] is empty."))
	user.hud_used?.update_ammo_hud(user, src)

/// Old attackby: the parent's first, then loading.
/obj/item/gun/projectile/gun_item(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/held = A.held
	. = ..()
	load_ammo(held, user)

/// Old attack_self.
/obj/item/gun/projectile/gun_operate(datum/act/op/A, callback as num)
	var/mob/user = A.actor
	. = ..()
	if(. == OP_OK)
		return OP_OK
	if(special_weapon_handling && !callback)
		return OP_DECLINE
	if(manual_chamber) // Gun Rework
		perform_op(user, src, "bolt_work", null, ORIGIN_SYSTEM, AUTH_PHYSICAL, with = list("stance" = (user.op_input_stance() == I_HURT ? I_HURT : I_HELP))) // Gun Rework
	else if(length(firemodes) > 1) // Gun Rework
		switch_firemodes(user)
	else
		unload_ammo(user)

/// Old attack_hand: unload from the off hand. Subtypes override it with ..(); FALSE goes on to pickup.
/obj/item/gun/projectile/proc/gun_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.get_inactive_hand() == src)
		unload_ammo(user, allow_dump=0)
		return OP_OK
	return OP_DECLINE

/obj/item/gun/projectile/afterattack(atom/A, mob/living/user)
	..()
	if(auto_eject && ammo_magazine && ammo_magazine.stored_ammo && !length(ammo_magazine.stored_ammo) && !(manual_chamber && chambered && chambered.BB != null)) // Manual Chambering
		ammo_magazine.forceMove(get_turf(src.loc))
		act_message(user, null, MSG_SELF(span_notice("[ammo_magazine] falls out and clatters on the floor!")), \
			MSG_OTHERS("[ammo_magazine] falls out and clatters on the floor!"))
		if(auto_eject_sound)
			playsound(src, auto_eject_sound, 40, 1)
		rel_take(src, nameof(ammo_magazine))
		user.hud_used?.update_ammo_hud(user, src)

/obj/item/gun/projectile/examine(mob/user)
	. = ..()
	if(ammo_magazine)
		. += "It has \a [ammo_magazine] loaded."
	. += "It has [getAmmo()] round\s remaining."

/obj/item/gun/projectile/proc/getAmmo() as num
	var/bullets = 0
	if(loaded)
		bullets += length(loaded)
	if(ammo_magazine && ammo_magazine.stored_ammo)
		bullets += length(ammo_magazine.stored_ammo)
	if(chambered)
		bullets += 1
	return bullets

// TGMC Ammo HUD Insertion
/obj/item/gun/projectile/has_ammo_counter()
	return TRUE

/obj/item/gun/projectile/get_ammo_type()
	if(load_method & MAGAZINE)
		if(chambered) // Do we have an ammo casing chambered
			var/obj/item/ammo_casing/A = chambered
			var/obj/item/projectile/P /*: path /obj/item/projectile */ = A.projectile_type
			return list(initial(P.hud_state), initial(P.hud_state_empty))
		else if(ammo_magazine && length(ammo_magazine.stored_ammo)) // Do we have a mag, and have ammo in the mag, but nothing chambered?
			var/obj/item/ammo_casing/A = ammo_magazine.stored_ammo[1]
			var/obj/item/projectile/P /*: path /obj/item/projectile */ = A.projectile_type
			return list(initial(P.hud_state), initial(P.hud_state_empty))
		else if(src.projectile_type) // Else, we're entirely empty, and irregardless of the mag we have loaded (as it's empty, or it would've passed the length check above), return the DEFAULT projectile_type on the gun, if set.
			var/obj/item/projectile/P /*: path /obj/item/projectile */ = src.projectile_type
			return list(initial(P.hud_state), initial(P.hud_state_empty))
		else
			return list("unknown", "unknown") // Safety, this shouldn't happen, but just in case
	else if(load_method & (SINGLE_CASING|SPEEDLOADER)) // Do we load with single casings OR speedloaders?
		if(chambered) // Do we have an ammo casing loaded in the chamber? All casings still have a projectile_type var.
			var/obj/item/ammo_casing/A = chambered
			var/obj/item/projectile/P /*: path /obj/item/projectile */ = A.projectile_type
			return list(initial(P.hud_state), initial(P.hud_state_empty)) // Return the casing's projectile_type ammo hud state
		else if(length(loaded)) // Else, is the gun loaded, but no ammo casings in chamber currently?
			var/obj/item/ammo_casing/A = loaded[1]
			var/obj/item/projectile/P /*: path /obj/item/projectile */ = A.projectile_type
			return list(initial(P.hud_state), initial(P.hud_state_empty)) // Return the ammunition loaded in the gun's hud_state
		else if(src.projectile_type) // Else, we're entirely empty, and have nothing loaded in the gun, and nothing in the chamber. Return the DEFAULT projectile_type on the gun, if set.
			var/obj/item/projectile/P /*: path /obj/item/projectile */ = src.projectile_type
			return list(initial(P.hud_state), initial(P.hud_state_empty))
		else
			return list("unknown", "unknown") // Safety, this shouldn't happen, but just in case
	else if(src.projectile_type) // Failsafe if we somehow don't pass the above. Return the DEFAULT projectile_type on the gun, if set.
		var/obj/item/projectile/P /*: path /obj/item/projectile */ = src.projectile_type
		return list(initial(P.hud_state), initial(P.hud_state_empty))
	else  // Failsafe if we somehow fail all three methods
		return list("unknown", "unknown")

/obj/item/gun/projectile/get_ammo_count()
	if(ammo_magazine) // Do we have a magazine loaded?
		var/shots_left /*: num */
		if(chambered && chambered.BB) // Do we have a bullet in the currently-chambered casing, if any?
			shots_left++
		for(var/obj/item/ammo_casing/bullet in ammo_magazine.stored_ammo)
			if(bullet.BB)
				shots_left++

		if(shots_left > 0)
			return shots_left
		else
			return 0 // No ammo left or failsafe.
	else if(loaded) // Do we use internal ammunition
		var/shots_left /*: num */
		if(chambered && chambered.BB) // Do we have a bullet in the currently-chambered casing, if any?
			shots_left++
		for(var/obj/item/ammo_casing/bullet in loaded)
			if(bullet.BB) // Only increment how many shots we have left if we're loaded.
				shots_left++

		if(shots_left > 0)
			return shots_left
		else
			return 0 // No ammo left or failsafe.
	else if(chambered) // If we don't have a magazine or internal ammunition loaded, but we have a casing in chamber, return the amount.
		return chambered.BB ? 1 : 0
	else // Failsafe, or completely unloaded
		return 0

#define BOLT_NOEVENT 0
#define BOLT_CLOSED 1
#define BOLT_OPENED 2
#define BOLT_LOCKED 4
#define BOLT_UNLOCKED 8
#define BOLT_CASING_EJECTED 16
#define BOLT_CASING_CHAMBERED 32

////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////
////////////// CADYN'S BALLISTICS ////////////////////////////////////////////////////////////////////////// ORIGINAL FROM FLUFFSTATION ////////
////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////

/obj/item/gun/projectile
	var/manual_chamber = TRUE as num
	var/only_open_load = FALSE as num
	var/auto_loading_type = CLOSED_BOLT | LOCK_MANUAL_LOCK | LOCK_SLAPPABLE as num
	var/misc_loading_flags = 0 as num
	var/bolt_name = "bolt" as text
	var/bolt_open = FALSE as num
	var/bolt_locked = FALSE as num
	var/bolt_release = "bolt release" as text|null
	var/sound_ejectchamber = SFX_WEAPONS_BALLISTICS_PISTOL_EJECTCHAMBER as text
	var/sound_eject = SFX_WEAPONS_BALLISTICS_PISTOL_EJECT as text
	var/sound_chamber = SFX_WEAPONS_BALLISTICS_PISTOL_CHAMBER as text
	special_handling = TRUE

/obj/item/gun/projectile/handle_post_fire(mob/user, atom/target, pointblank=0 as num, reflex=0 as num)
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

	if(chambered)
		chambered.expend()
		if(!manual_chamber) process_chambered()
	if(manual_chamber && auto_loading_type)
		bolt_toggle()

/// Works the bolt; `stance` I_HURT slaps the release (flavour).
/obj/item/gun/projectile/proc/bolt_handle(datum/act/op/A) as null
	var/mob/user = A.actor
	var/stance = A.arg("stance")
	var/previous_chambered = chambered
	var/result = bolt_toggle(TRUE)
	if(!result)
		to_chat(user,span_notice("Nothing happens."))
	else
		var/closed = CHECK_BITFIELD(result,BOLT_CLOSED)
		var/opened = CHECK_BITFIELD(result,BOLT_OPENED)
		var/locked = CHECK_BITFIELD(result,BOLT_LOCKED)
		var/unlocked = CHECK_BITFIELD(result,BOLT_UNLOCKED)
		var/casing_ejected = CHECK_BITFIELD(result,BOLT_CASING_EJECTED)
		var/close_open_ejected = casing_ejected ? ", which causes \the [previous_chambered] to be ejected, as well as" : ","
		var/other_ejected = CHECK_BITFIELD(result,BOLT_CASING_CHAMBERED) ? " and causing \the [previous_chambered] to be ejected" : ", causing \the [previous_chambered] to be ejected"
		other_ejected = casing_ejected ? other_ejected : ""
		var/casing_chambered = CHECK_BITFIELD(result,BOLT_CASING_CHAMBERED) ? ", chambering a new round" : ""
		if(closed && opened)
			playsound(src, sound_ejectchamber, 50, 0)
			act_message(user, null, MSG_SELF(span_notice("You pull back \the [bolt_name] before releasing it[close_open_ejected] causing it to slide forward again[casing_chambered].")), \
				MSG_OTHERS(span_notice("%U% pulls back \the [bolt_name] before releasing it[close_open_ejected] causing it to slide forward again[casing_chambered].")))
			user.hud_used?.update_ammo_hud(user, src)
		else if(opened)
			playsound(src, sound_eject, 50, 0)
			if(locked)
				if(CHECK_BITFIELD(auto_loading_type,LOCK_MANUAL_LOCK))
					playsound(src, sound_ejectchamber, 50, 0)
					act_message(user, null, MSG_SELF(span_notice("You pull back \the [bolt_name] and lock it in the open position[other_ejected][casing_chambered].")), \
						MSG_OTHERS(span_notice("%U% pulls back \the [bolt_name] and locks it in the open position[casing_chambered][other_ejected].")))
				else
					act_message(user, null, MSG_SELF(span_notice("You pull back \the [bolt_name] before releasing it, causing it to lock in the open position[casing_chambered][other_ejected].")), \
						MSG_OTHERS(span_notice("%U% pulls back \the [bolt_name] before releasing it, causing it to lock in the open position[casing_chambered][other_ejected].")))
			else
				act_message(user, null, MSG_SELF(span_notice("You pull back \the [bolt_name][casing_chambered][other_ejected].")), \
					MSG_OTHERS(span_notice("%U% opens \the [bolt_name][casing_chambered][other_ejected].")))
		else if(closed)
			playsound(src, sound_chamber, 50, 0)
			if(unlocked)
				if(bolt_release)
					if(stance == I_HURT && CHECK_BITFIELD(auto_loading_type,LOCK_SLAPPABLE))
						act_message(user, null, MSG_SELF(span_notice("You slap the [bolt_release], causing \the [bolt_name] to slide forward[casing_chambered]!")), \
							MSG_OTHERS(span_notice("%U% slaps the [bolt_release], causing \the [bolt_name] to slide forward[casing_chambered]!")))
					else
						act_message(user, null, MSG_SELF(span_notice("You press the [bolt_release], causing \the [bolt_name] to slide forward[casing_chambered].")), \
							MSG_OTHERS(span_notice("%U% presses the [bolt_release], causing \the [bolt_name] to slide forward[casing_chambered].")))
				else
					act_message(user, null, MSG_SELF(span_notice("You pull \the [bolt_name] back the rest of the way, causing it to slide forward[casing_chambered].")), \
						MSG_OTHERS(span_notice("%U% pulls \the [bolt_name] back the rest of the way, causing it to slide forward[casing_chambered].")))
			else
				act_message(user, null, MSG_SELF(span_notice("You close \the [bolt_name][casing_chambered].")), \
					MSG_OTHERS(span_notice("%U% closes \the [bolt_name][casing_chambered].")))
		user.hud_used?.update_ammo_hud(user, src)

/obj/item/gun/projectile/proc/bolt_toggle(manual as num) as num
	if(!bolt_open)
		if(auto_loading_type)
			var/able_to_lock = (CHECK_BITFIELD(auto_loading_type,LOCK_OPEN_EMPTY) || (CHECK_BITFIELD(auto_loading_type,LOCK_MANUAL_LOCK) && manual))
			if(CHECK_BITFIELD(auto_loading_type,OPEN_BOLT))
				set_bolt_open(TRUE)
				var/ejected = process_chambered()
				var/output = BOLT_OPENED
				if(ejected) output |= BOLT_CASING_EJECTED
				return output
			else if(length(loaded) || (ammo_magazine && length(ammo_magazine.stored_ammo)) || !able_to_lock)
				var/ejected = process_chambered()
				var/chambering = chamber_bullet()
				var/output = BOLT_OPENED | BOLT_CLOSED
				if(ejected) output |= BOLT_CASING_EJECTED
				if(chambering) output |= BOLT_CASING_CHAMBERED
				return output
			else
				if(!manual)
					visible_message(src,span_notice("The [src] fires its last round, causing the [bolt_name] to lock."))
				set_bolt_open(TRUE)
				bolt_locked = TRUE
				var/ejected = process_chambered()
				var/output = BOLT_OPENED | BOLT_LOCKED
				if(ejected) output |= BOLT_CASING_EJECTED
				return output
		else
			set_bolt_open(TRUE)
			var/ejected = process_chambered()

			var/output = BOLT_OPENED
			if(ejected) output |= BOLT_CASING_EJECTED
			return output
	else
		if(auto_loading_type)
			if(CHECK_BITFIELD(auto_loading_type,OPEN_BOLT))
				if(length(loaded) || (ammo_magazine && length(ammo_magazine.stored_ammo)))
					if(!manual)
						var/ejected = process_chambered()
						var/output = BOLT_CLOSED | BOLT_OPENED
						if(ejected) output |= BOLT_CASING_EJECTED
						return output
					else
						return BOLT_NOEVENT
				else
					set_bolt_open(FALSE)
					return BOLT_CLOSED
			else if(bolt_locked)
				var/chambering = FALSE
				if(!chambered)
					chambering = chamber_bullet()
				bolt_locked = FALSE
				set_bolt_open(FALSE)
				var/output = BOLT_CLOSED | BOLT_UNLOCKED
				if(chambering) output |= BOLT_CASING_CHAMBERED
				return output
			else
				set_bolt_open(FALSE)
				return BOLT_CLOSED
		else
			set_bolt_open(FALSE)
			var/output = BOLT_CLOSED
			var/chambering = chamber_bullet()
			if(chambering) output |= BOLT_CASING_CHAMBERED
			return output

/obj/item/gun/projectile/proc/chamber_bullet() as num
	if(chambered)
		return FALSE
	var/obj/item/ammo_casing/to_chamber
	if(length(loaded))
		to_chamber = loaded[1] //load next casing.
		if(handle_casings != HOLD_CASINGS)
			own_take_member(src, nameof(loaded), to_chamber)
	else if(ammo_magazine && length(ammo_magazine.stored_ammo))
		to_chamber = ammo_magazine.stored_ammo[length(ammo_magazine.stored_ammo)]
		if(handle_casings != HOLD_CASINGS)
			own_take_member(ammo_magazine, nameof(ammo_magazine.stored_ammo), to_chamber)
	rel_set(src, nameof(chambered), to_chamber)
	if(to_chamber)
		return TRUE
	else
		return FALSE

// Feeds rounds one at a time from a loose handful into a gun with an internal
// store (revolver / shotgun / internal-mag), respecting capacity and bolt state.
/obj/item/gun/projectile/proc/feed_from_handful(obj/item/ammo_magazine/handful/H, mob/user) as null
	if(!(load_method & (SINGLE_CASING|SPEEDLOADER)) || (misc_loading_flags & INTERNAL_MAG_SEPARATE))
		to_chat(user, span_warning("You can't thumb loose rounds into \the [src]."))
		return
	if(H.caliber != caliber)
		to_chat(user, span_warning("\The [H] doesn't fit \the [src]."))
		return
	if(only_open_load && !bolt_open)
		to_chat(user, span_warning("[src] must have its bolt open to be loaded!"))
		return
	if(length(loaded) >= max_shells)
		to_chat(user, span_warning("[src] is full."))
		return
	to_chat(user, span_notice("You start feeding rounds into \the [src]."))
	if(can_feed_from(H))
		var/datum/op_result/feeding = perform_op(user, src, "feed_rounds", H, ORIGIN_SYSTEM, AUTH_PHYSICAL)
		if(feeding.outcome == ACT_REFUSED)
			feed_done(H, user, 0)
		return
	feed_done(H, user, 0)

/// TRUE while the handful's next round fits and there is room for it.
/obj/item/gun/projectile/proc/can_feed_from(obj/item/ammo_magazine/handful/H) as num
	if(QDELETED(H) || !length(H.stored_ammo) || length(loaded) >= max_shells)
		return FALSE
	var/obj/item/ammo_casing/rd = H.stored_ammo[length(H.stored_ammo)]
	return rd.caliber == caliber

/obj/item/gun/projectile/proc/feed_time(datum/act/op/A) as num
	return reload_time

/// Another round follows while the handful's next one fits and there is room for it.
/obj/item/gun/projectile/proc/feed_more(datum/act/op/A) as num
	var/obj/item/ammo_magazine/handful/H = A.held
	return read_once(can_feed_from(H))

/// One round fed per lap; re-validated after the wait, the handful may have shrunk or moved.
/obj/item/gun/projectile/proc/feed_round(datum/act/op/A) as null
	var/obj/item/ammo_magazine/handful/H = A.held
	if(!can_feed_from(H))
		return
	var/obj/item/ammo_casing/rd = H.stored_ammo[length(H.stored_ammo)]
	rd.forceMove(src)
	rel_move(H, nameof(H.stored_ammo), src, nameof(loaded), rd)
	moveElement(loaded, length(loaded), 1) //to the head of the list
	play_sfx(src, SFX_WEAPONS_EMPTY)
	var/mob/user = A.actor
	user.hud_used?.update_ammo_hud(user, src)

/obj/item/gun/projectile/proc/feed_ended(datum/act/op/A) as null
	feed_done(A.held, A.actor, A.laps())

/obj/item/gun/projectile/proc/feed_done(obj/item/ammo_magazine/handful/H, mob/user, count as num) as null
	if(count && user)
		act_message(user, src, MSG_SELF(span_notice("You load [count] round\s into %T%.")), MSG_OTHERS("%U% feeds [count] round\s into %T%."))
	if(H && !QDELETED(H) && !length(H.stored_ammo))
		consume(H, user)

// Attempts to load A into src, depending on the type of thing being loaded and the load_method.
// Handles magazine/speedloader/single-casing/storage bulk loads, including the manual-chamber
// and bolt mechanics keyed off auto_loading_type.
/// Why magazine AM can't load into this gun now, or null: the magazine well's rules in order (admission.md D6: the well's accepts, then its
/// state), a pure read the load and anything that asks first share. The loading method it would use is magazine_method().
/obj/item/gun/projectile/proc/magazine_refusal(obj/item/ammo_magazine/AM) as /datum/msg/instance
	if(!(load_method & AM.mag_type) || caliber != AM.caliber || allowed_magazines && !is_type_in_list(AM, allowed_magazines))
		return msg_reason("[AM] won't load into [src]!")
	switch(magazine_method(AM))
		if(MAGAZINE)
			if(ammo_magazine)
				return msg_reason("[src] already has a magazine loaded.")
			if(manual_chamber && CHECK_BITFIELD(auto_loading_type,OPEN_BOLT) && bolt_open)
				return msg_reason("This is an open bolt gun. Make sure you close the bolt before inserting a new magazine.")
		if(SPEEDLOADER)
			if(only_open_load && !bolt_open)
				return msg_reason("[src] must have its bolt open to be loaded!")
			if(length(loaded) >= max_shells)
				return msg_reason("[src] is full!")
	return null

/// How magazine AM loads: MAGAZINE (the well) or SPEEDLOADER (round by round); magazine when both apply.
/obj/item/gun/projectile/proc/magazine_method(obj/item/ammo_magazine/AM) as num
	. = AM.mag_type & load_method
	if(. == (MAGAZINE & SPEEDLOADER))
		. = MAGAZINE //Default to magazine if both are valid

/obj/item/gun/projectile/proc/load_ammo(obj/item/A, mob/user) as null
	if(istype(A, /obj/item/ammo_magazine/handful)) //loose-round stack: deliberate per-round feed
		feed_from_handful(A, user)
		return
	if(istype(A, /obj/item/ammo_magazine))
		var/obj/item/ammo_magazine/AM = A
		var/refused = magazine_refusal(AM)
		if(refused)
			to_chat(user, span_warning(reason_text(refused)))
			return
		switch(magazine_method(AM))
			if(MAGAZINE)
				if(!move_into(src, nameof(src.ammo_magazine), AM, user))
					return
				act_message(user, src, MSG_SELF(span_notice("You insert [AM] into %T%.")), MSG_OTHERS("%U% inserts [AM] into %T%."))
				if(manual_chamber && CHECK_BITFIELD(auto_loading_type,CHAMBER_ON_RELOAD) && bolt_open && !chambered)
					chamber_bullet()
					bolt_toggle()
				play_sfx(src, SFX_WEAPONS_FLIPBLADE)
				user.hud_used?.update_ammo_hud(user, src)
			if(SPEEDLOADER)
				var/count = 0
				for(var/obj/item/ammo_casing/C in AM.stored_ammo)
					if(length(loaded) >= max_shells)
						break
					if(C.caliber == caliber)
						C.forceMove(src)
						rel_move(AM, nameof(AM.stored_ammo), src, nameof(loaded), C) //should probably go inside an ammo_magazine proc, but I guess less proc calls this way...
						count++
				if(count)
					act_message(user, src, MSG_SELF(span_notice("You load [count] round\s into %T%.")), MSG_OTHERS("%U% reloads %T%."))
					play_sfx(src, SFX_WEAPONS_EMPTY)
					user.hud_used?.update_ammo_hud(user, src)
	else if(istype(A, /obj/item/ammo_casing))
		var/obj/item/ammo_casing/C = A
		if(caliber != C.caliber)
			return
		if(!(load_method & SINGLE_CASING) || (misc_loading_flags & INTERNAL_MAG_SEPARATE)) //INTERNAL_MAG_SEPARATE is pretty much exclusively for the SPAS-12
			if(manual_chamber)
				if(!CHECK_BITFIELD(auto_loading_type,OPEN_BOLT))
					if(!chambered)
						if(bolt_open)
							chamber_by_hand(user, C, 0.5 SECONDS, "[user] slides \the [C] into the [src]'s chamber.")
							return
						else if(!(CHECK_BITFIELD(auto_loading_type,LOCK_OPEN_EMPTY) || (CHECK_BITFIELD(auto_loading_type,LOCK_MANUAL_LOCK))))
							chamber_by_hand(user, C, 1.5 SECONDS, "[user] holds open \the [src]'s [bolt_name] and slides [C] into the chamber before letting the bolt close again.")
							return
						else
							to_chat(user,span_warning("Open the bolt first before chambering a round!"))
							return
					else
						to_chat(user,span_warning("Eject the current chambered round before trying to chamber a new one!"))
						return
				else
					to_chat(user,span_warning("You can't manually chamber rounds with an open bolt gun!"))
					return
			else
				return
		if(only_open_load && !bolt_open)
			to_chat(user, span_warning("[src] must have its bolt open to be loaded!"))
			return
		if(length(loaded) >= max_shells)
			to_chat(user, span_warning("[src] is full."))
			return

		if(!move_into(src, nameof(src.loaded), C, user))
			return
		moveElement(loaded, length(loaded), 1) //to the head of the list
		act_message(user, src, MSG_SELF(span_notice("You insert \a [C] into %T%.")), MSG_OTHERS("%U% inserts \a [C] into %T%."))
		play_sfx(src, SFX_WEAPONS_EMPTY)
		user.hud_used?.update_ammo_hud(user, src)

	else if(istype(A, /obj/item/storage))
		var/obj/item/storage/storage = A
		if(!(load_method & SINGLE_CASING))
			return //incompatible

		to_chat(user, span_notice("You start loading \the [src]."))
		var/list/rounds /*: list(/obj/item/ammo_casing) */ = list()
		for(var/obj/item/ammo_casing/ammo in contents_of(storage))
			if(caliber == ammo.caliber)
				rounds += ammo
		after(src, 1 SECOND, PROC_REF(load_from_storage), with = list(user, rounds))


/// Loads the next matching round from a box, one a second.
/obj/item/gun/projectile/proc/load_from_storage(mob/user, list/rounds) as null
	if(QDELETED(user))
		return
	var/obj/item/ammo_casing/ammo
	while(length(rounds) && !ammo)
		ammo = rounds[1]
		rounds.Cut(1, 2)
		if(QDELETED(ammo))
			ammo = null
	if(!ammo)
		return
	load_ammo(ammo, user)
	user.hud_used?.update_ammo_hud(user, src)
	if(length(loaded) >= max_shells)
		to_chat(user, span_warning("[src] is full."))
		return
	after(src, 1 SECOND, PROC_REF(load_from_storage), with = list(user, rounds))

/// Slides the casing into the chamber by hand: the wait is the time the way of doing it takes.
/obj/item/gun/projectile/proc/chamber_by_hand(mob/user, obj/item/ammo_casing/C, duration as num, message as text) as null
	perform_op(user, src, "chamber_round", C, ORIGIN_SYSTEM, AUTH_PHYSICAL, with = list("duration" = duration, "message" = message))

/obj/item/gun/projectile/proc/chamber_time(datum/act/op/A) as num
	return A.arg("duration")

/// A round slid into the chamber by hand.
/obj/item/gun/projectile/proc/chamber_round(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/ammo_casing/C = A.held
	var/message = A.arg("message")
	if(chambered)
		return
	act_message(user, src, MSG_SELF(span_notice("You slide %I% into %T%'s chamber.")), MSG_OTHERS(span_notice(message)), item = C)
	rel_set(src, nameof(chambered), C)
	user.hud_used.update_ammo_hud(user, src)
	user.remove_from_mob(C)
	C.forceMove(src)

/obj/item/gun/projectile/special_check(mob/user)
	if(..())
		if(manual_chamber)
			if(CHECK_BITFIELD(auto_loading_type,OPEN_BOLT) && !bolt_open)
				to_chat(user,span_warning("This is an open bolt gun! You need to open the bolt before firing it!"))
				return 0
			else if(CHECK_BITFIELD(auto_loading_type,CLOSED_BOLT) && bolt_open)
				to_chat(user,span_warning("This is a closed bolt gun! You need to close the bolt before firing it!"))
				return 0
			else if((!auto_loading_type) && bolt_open)
				to_chat(user,span_warning("This is a manual action gun, the bolt or chamber must be closed before firing it!"))
				return 0
			else
				return 1
		else
			return 1

#undef BOLT_NOEVENT
#undef BOLT_CLOSED
#undef BOLT_OPENED
#undef BOLT_LOCKED
#undef BOLT_UNLOCKED
#undef BOLT_CASING_EJECTED
#undef BOLT_CASING_CHAMBERED

