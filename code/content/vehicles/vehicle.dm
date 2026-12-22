
/obj/vehicle
	light_on = FALSE // its declared light starts switched off (code/modules/lighting/glow.dm)
	name = "vehicle"
	icon = 'icons/obj/vehicles.dmi'
	layer = MOB_LAYER + 0.1 //so it sits above objects including mobs
	density = TRUE
	anchored = TRUE
	animate_movement=1

	can_buckle = TRUE

	var/mechanical = TRUE as num // If false, doesn't care for things like cells, engines, EMP, keys, etc.
	var/list/attack_log //: list(text)
	var/on = 0 as num
	max_integrity = 100	//do not forget to set max_integrity for your vehicle!
	var/fire_dam_coeff = 1.0 as num
	var/brute_dam_coeff = 1.0 as num
	var/open = 0 as num	//Maint panel
	var/locked = 1 as num
	var/emagged = 0 as num
	var/powered = 0 as num		//set if vehicle is powered and should use fuel when moving
	var/move_delay = 1 as num	//set this to limit the speed of the vehicle
	/// Blocks the next flat move until move_delay after the last move (inclusive: moving is allowed on the tick it ends).
	COOLDOWN_DECLARE(move_cooldown)

	var/obj/item/cell/cell
	var/charge_use = 5 as num	//set this to adjust the amount of power the vehicle uses per move

	var/paint_color = "#666666" as text //For vehicles with special paint overlays.

	var/atom/movable/load		//all vehicles can take a load, since they should all be a least drivable
	var/load_item_visible = 1 as num	//set if the loaded item should be overlayed on the vehicle sprite
	/// What a trolley shows of its load: a snapshot of the load, taken (and nudged by the load offsets) when it was put on. Null with no visible load.
	var/image/load_image
	var/load_offset_x = 0 as num		//pixel_x offset for item overlay
	var/load_offset_y = 0 as num		//pixel_y offset for item overlay
	var/mob_offset_y = 0 as num		//pixel_y offset for mob overlay

	var/datum/looping_sound/idle_carengine/soundloop // Looping engine audio.

	/// Whether it was running when the EMP took it down (it restarts when the outage lapses).
	var/emp_was_on = FALSE as num


/// A vehicle runs unless a pulse knocked its engine out (emp_disable() holds it down).
STAT(/obj/vehicle, operable, ALL, virtual = TRUE)

CAPABILITIES(/obj/vehicle)
	extend(/datum/act/hit/generic, instead(then(PROC_REF(smashed_by))))
	configure(buckle_rules(movable = 1, lying = 0))
	configure(light_glow(range = 3))
	owns_one(nameof(soundloop), /datum/looping_sound/idle_carengine, starts = /datum/looping_sound/idle_carengine)
	op("vehicle_item", item(/obj/item), then(PROC_REF(interaction_vehicle_item)))
	emp_disable(PROC_REF(emp_outage))
	on_change(STAT_OPERABLE, ANY, then(PROC_REF(emp_state_changed)))
	emag(then(PROC_REF(on_emag)), repeatable = TRUE, powered = FALSE)
	op("use_crowbar", tool(TOOL_CROWBAR), wait(0), then(PROC_REF(crowbar_used)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), wait(0), then(PROC_REF(screwdriver_used)))
	op("use_welder", tool(TOOL_WELDER), wait(0), costs(RES_FUEL, 0), then(PROC_REF(welder_used)))
	owns_one(nameof(cell), on_destroy = ON_DESTROY_CONTAINED)
	ref_one(nameof(load))

//-------------------------------------------
// Standard procs
//-------------------------------------------
///obj/vehicle/New()
//	..()
// //spawn the cell you want in each vehicle // Commented out in favour of initialize.


//BUCKLE HOOKS

/obj/vehicle/buckle_mob(mob/living/M, authority /*: num|/datum/authority_grant */ = null, check_loc = TRUE as num)
	. = ..()
	M.refresh_submersion()
	if(riding_datum)
		rel_set(riding_datum, nameof(riding_datum.ridden), src)
		riding_datum.handle_vehicle_offsets()

/obj/vehicle/unbuckle_mob(mob/living/buckled_mob, force = FALSE as num)
	. = ..(buckled_mob, force)
	buckled_mob?.refresh_submersion()
	if(riding_datum)
		riding_datum.restore_position(buckled_mob)
		riding_datum.handle_vehicle_offsets() // So the person in back goes to the front.

/obj/vehicle/Move(atom/newloc, direct = 0 as num, movetime as num)
	var/turf/newturf = newloc
	var/zmove = (newturf && z != newturf.z)

	if(!zmove && COOLDOWN_TIMELEFT(src, move_cooldown) > 0) //This AND the riding datum move speed limit?
		return FALSE

	if(!zmove && mechanical && on && powered && cell.charge < charge_use)
		turn_off()
		return FALSE

	. = ..()
	if(.)
		COOLDOWN_START(src, move_cooldown, move_delay)

	if(!zmove && mechanical && on && powered)
		cell.use(charge_use)

	// A load inside the vehicle (a trolley's machine, load_object() in cargo_train.dm) moves with it and is drawn as an overlay; a
	// buckled mob is moved by atom/movable/Move. Only a load on the turf is carried along.
	if(load && load.loc != src && !(load in src?.buckled_mob_list()))
		load.forceMove(loc)

/// Old attackby: mechanical vehicles take cells (and swallow every other item); others take weapon hits.
/obj/vehicle/proc/interaction_vehicle_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W, /obj/item/hand_labeler))
		return TRUE
	if(mechanical)
		if(istype(W, /obj/item/cell) && !cell && open)
			insert_cell(W, user)
		return TRUE
	if(combat_of(W).force && W.obj_damage_type())
		user.setClickCooldown(user.get_attack_speed(W))
		switch(W.obj_damage_type())
			if(BURN)
				receive_weapon_hit(W, user, combat_of(W).force * fire_dam_coeff, INJURY_BURN, silent = FALSE)
			if(BRUTE)
				receive_weapon_hit(W, user, combat_of(W).force * brute_dam_coeff, silent = FALSE)
		return OP_PASS
	return OP_DECLINE

/obj/vehicle/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(!mechanical)
		return OP_DECLINE
	if(locked)
		return OP_OK
	set_open(!open)
	to_chat(user, span_notice("Maintenance panel is now [open ? "opened" : "closed"]."))
	playsound(src, sounds_of(tool).use, 50, TRUE)
	return OP_OK

/obj/vehicle/proc/crowbar_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!mechanical)
		return OP_DECLINE
	if(!cell || !open)
		return OP_OK
	remove_cell(user)
	return OP_OK

/obj/vehicle/proc/welder_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(!mechanical)
		return OP_DECLINE
	if(!open || get_integrity() >= max_integrity)
		return OP_OK
	var/obj/item/weldingtool/welder = tool.get_welder()
	if(!welder?.remove_fuel(0, user))
		return OP_OK
	repair_damage(10)
	user.setClickCooldown(user.get_attack_speed(tool))
	playsound(src, sounds_of(welder).use, 50, TRUE)
	act_message(user, src, MSG_SELF(span_blue("You repair %T%!")), MSG_OTHERS(span_red("%U% repairs %T%!")))
	return OP_OK

/obj/vehicle/proc/adjust_health(amount as num) as null
	if(amount < 0)
		take_damage(-amount, BRUTE, MELEE)
	else
		repair_damage(amount)

/// emp_disable()'s outage: 30 s over the severity, for a mechanical vehicle only.
/obj/vehicle/proc/emp_outage(severity as num) as num
	return mechanical ? 30 SECONDS / max(severity, 1) : 0

/// Down: sparks and the engine dies. Back: it restarts if it was running.
/obj/vehicle/proc/emp_state_changed(datum/act/A) as null
	if(!emp_disabled(src))
		stat_remove(EMPED)
		if(emp_was_on)
			turn_on()
		emp_was_on = FALSE
		return
	emp_was_on = on
	stat_add(EMPED)
	var/obj/effect/overlay/pulse2 = new /obj/effect/overlay(src.loc)
	pulse2.set_icon('icons/effects/effects.dmi')
	pulse2.set_icon_state("empdisable")
	pulse2.name = "emp sparks"
	pulse2.set_anchored(TRUE)
	pulse2.set_dir(pick(GLOB.cardinal))

	pulse2.expire(1 SECOND)
	if(on)
		turn_off()

// For downstream compatibility (in particular Paradise)
//-------------------------------------------
// Vehicle procs
//-------------------------------------------
/obj/vehicle/proc/turn_on() as num
	if(!mechanical || has_stat(MACHINE_STAT_ANY))
		return FALSE
	if(!cell)
		return FALSE
	if(powered && cell.charge < charge_use)
		return FALSE
	if(on)
		return FALSE
	set_on(1)
	play_sfx(src, SFX_EFFECTS_VEHICLE_IGNITION_CAR) // New sound effects.
	soundloop.start()
	set_glow(src, GLOW(glow_of_type(type).range, null, null))
	return TRUE

/obj/vehicle/proc/turn_off() as num
	if(!on)
		return FALSE
	if(!mechanical)
		return FALSE
	set_on(0)
	play_sfx(src, SFX_EFFECTS_VEHICLE_ENGINE_OFF) // New sound effects.
	soundloop.stop()
	set_glow(src, GLOW(0, null, null))

/obj/vehicle/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!mechanical)
		return OP_DECLINE

	if(!emagged)
		emagged = 1
		if(locked)
			locked = 0
			to_chat(user, span_warning("You bypass [src]'s controls."))
		return OP_OK
	return OP_DECLINE

/obj/vehicle/proc/explode() as null
	src.visible_message(span_bolddanger("[src] blows apart!"), 1)
	play_sfx(src, SFX_EFFECTS_EXPLOSIONS_VEHICLEEXPLOSION) // New sound effects.
	var/turf/Tsec = get_turf(src)

	//stuns people who are thrown off a train that has been blown up
	if(isliving(load))
		var/mob/living/M = load
		M.apply_effects(5, 5)

	unload()

	if(mechanical)
		new /obj/item/stack/rods(Tsec)
		new /obj/item/stack/rods(Tsec)
		new /obj/item/stack/cable_coil/cut(Tsec)
		gibs(Tsec, null, /obj/effect/gibspawner/robot)
		new /obj/effect/decal/cleanable/blood/oil(src.loc)

		if(cell)
			cell.forceMove(Tsec)
			rel_take(src, nameof(cell))

	destroyed(src, null, "explosion")

/obj/vehicle/atom_destruction(damage_flag as num|text)
	. = ..()
	explode()

/obj/vehicle/proc/powercheck() as null
	if(!mechanical)
		return

	if(!cell && !powered)
		return

	if(!cell && powered)
		turn_off()
		return

	if(cell.charge < charge_use)
		turn_off()
		return

	if(cell && powered)
		turn_on()
		return

/obj/vehicle/proc/insert_cell(obj/item/cell/C, mob/living/carbon/human/H) as null
	if(!mechanical)
		return
	if(cell)
		return
	if(!istype(C))
		return

	if(!move_into(src, nameof(src.cell), C, H))
		return
	powercheck()
	to_chat(H, span_notice("You install [C] in [src]."))

/obj/vehicle/proc/remove_cell(mob/living/carbon/human/H) as null
	if(!mechanical)
		return
	if(!cell)
		return

	to_chat(H, span_notice("You remove [cell] from [src]."))
	cell.forceMove(get_turf(H))
	H.put_in_hands(cell)
	rel_take(src, nameof(cell))
	powercheck()

/obj/vehicle/proc/RunOver(mob/living/M) as null
	return		//write specifics for different vehicles

//-------------------------------------------
// Loading/unloading procs
//
// Set specific item restriction checks in
// the vehicle load() definition before
// calling this parent proc.
//-------------------------------------------
/obj/vehicle/proc/load(atom/movable/C, mob/living/user) as num
	//This loads objects onto the vehicle so they can still be interacted with.
	//Define allowed items for loading in specific vehicle definitions.
	if(!isturf(C.loc)) //To prevent loading things from someone's inventory, which wouldn't get handled properly.
		return 0
	if(load || C.anchored)
		return 0

	// if a create/closet, close before loading
	if(istype(C, /obj/structure/closet))
		var/obj/structure/closet/crate = C
		crate.close()

	C.forceMove(loc)
	C.set_dir(dir)
	C.set_anchored(TRUE)

	rel_set(src, nameof(load), C)

	if(load_item_visible)
		C.set_pixel_x(C.pixel_x + load_offset_x)
		if(ismob(C))
			C.set_pixel_y(C.pixel_y + mob_offset_y)
		else
			C.set_pixel_y(C.pixel_y + load_offset_y)
		C.set_layer(layer + 0.1)

	if(ismob(C) && user)
		user_buckle_mob(C, user)

	return 1

/obj/vehicle/proc/unload(mob/user, direction /*: /mob|num */) as num
	if(!load)
		return

	var/turf/dest = null

	//find a turf to unload to
	if(direction)	//if direction specified, unload in that direction
		dest = get_step(src, direction)
	else if(user)	//if a user has unloaded the vehicle, unload at their feet
		dest = get_turf(user)

	if(!dest)
		dest = get_step_to(src, get_step(src, turn(dir, 90))) //try unloading to the side of the vehicle first if neither of the above are present

	//if these all result in the same turf as the vehicle or nullspace, pick a new turf with open space
	if(!dest || dest == get_turf(src))
		var/list/options /*: list(/turf) */ = new()
		for(var/test_dir in GLOB.alldirs)
			var/new_dir = get_step_to(src, get_step(src, test_dir))
			if(new_dir && load.Adjacent(new_dir))
				options += new_dir
		if(options.len)
			dest = pick(options)
		else
			dest = get_turf(src)	//otherwise just dump it on the same turf as the vehicle

	if(!isturf(dest))	//if there still is nowhere to unload, cancel out since the vehicle is probably in nullspace
		return 0

	load.forceMove(dest)
	load.set_dir(get_dir(loc, dest))
	load.set_anchored(FALSE) //we can only load non-anchored items, so it makes sense to set this to false
	if(ismob(load))
		var/mob/L = load
		L.set_pixel_x(L.default_pixel_x)
		L.set_pixel_y(L.default_pixel_y)
	else
		load.pixel_x = initial(load.pixel_x)
		load.pixel_y = initial(load.pixel_y)
	load.layer = initial(load.layer)

	if(ismob(load))
		unbuckle_mob(load)

	rel_clear(src, nameof(load))

	return 1

//-------------------------------------------------------
// Stat update procs
//-------------------------------------------------------
/obj/vehicle/proc/update_stats() as null
	return

/obj/vehicle/proc/smashed_by(datum/act/hit/generic/A) as num
	var/mob/user = A.attacker
	var/damage = A.damage
	var/attack_message = A.attack_verb
	if(!damage)
		return OP_OK
	act_message(user, src, others = span_danger("%U% [attack_message] %T%!"))
	add_attack_logs(user, src, "attacked")
	user.do_attack_animation(src)
	receive_generic_attack(user, damage)
	return OP_OK

// Thin override so any damage source leaks a little oil on mechanical vehicles.
/obj/vehicle/take_damage(damage_amount as num, damage_type = BRUTE as text, damage_flag = "" as text, sound_effect = TRUE as num, attack_dir as num, armour_penetration = 0 as num)
	. = ..()
	if(. && mechanical && prob(10))
		new /obj/effect/decal/cleanable/blood/oil(src.loc)

//----------------------------
// Engine sounds datum
//----------------------------

/datum/looping_sound/idle_carengine
	mid_sounds = 'sound/effects/vehicle/engine_loop.ogg'
	mid_length = 2.60 SECONDS
	chance = 100
	volume = 10
	exclusive = TRUE
	volume_chan = VOLUME_CHANNEL_AMBIENCE


