// Contains the rapid construction device.
/obj/item/rcd
	name = "rapid construction device"
	desc = "A device used to rapidly build and deconstruct. Reload with compressed matter cartridges."
	icon = 'icons/obj/tools.dmi'
	icon_state = "rcd"
	item_state = "rcd"
	flags = NOBLUDGEON
	w_class = ITEMSIZE_NORMAL
	MATERIAL_BULK(DEFAULT_WALL_MATERIAL, 50000)
	var/stored_matter = 0 as num
	var/max_stored_matter = RCD_MAX_CAPACITY as num
	var/ranged = FALSE as num
	var/allow_concurrent_building = FALSE as num // If true, allows for multiple RCD builds at the same time.
	var/mode_index = 1 as num
	var/can_remove_rwalls = FALSE as num
	var/airlock_type = /obj/machinery/door/airlock //: path
	var/window_type = "rglass" as text // the window it builds: a key of the switch in the wall rcd code
	var/material_to_use = DEFAULT_WALL_MATERIAL as text // So badmins can make RCDs that print diamond walls.
	var/make_rwalls = FALSE as num // If true, when building walls, they will be reinforced.

TYPE_TABLE_DECLARE(/obj/item/rcd, rcd_modes, list(RCD_FLOORWALL, RCD_AIRLOCK, RCD_WINDOWGRILLE, RCD_DECONSTRUCT, RCD_WINDOOR, RCD_FIRELOCK, RCD_FRAME, RCD_WALLFRAME, RCD_CONVEYOR, RCD_TURRET))

/obj/item/rcd/examine(mob/user)
	. = ..()
	. += display_resources()

// Used to show how much stuff (matter units, cell charge, etc) is left inside.
/obj/item/rcd/proc/display_resources() as text
	return "It currently holds [stored_matter]/[max_stored_matter] matter-units."

// Removes resources if the RCD can afford it.
/obj/item/rcd/proc/consume_resources(amount as num) as num
	if(!can_afford(amount))
		return FALSE
	set_stored_matter(stored_matter - amount)
	return TRUE

// Useful for testing before actually paying (e.g. before a timed action).
/obj/item/rcd/proc/can_afford(amount as num) as num
	return stored_matter >= amount

/obj/item/rcd/proc/power_output_envelope(amount as num) as num
	return 1

/obj/item/rcd/proc/record_enhanced_output(amount as num, output_envelope as num) as null
	return

/obj/item/rcd/afterattack(atom/A, mob/living/user, proximity as num)
	if(!ranged && !proximity)
		return FALSE
	use_rcd(A, user)

// Used to call rcd_act() on the atom hit.
/obj/item/rcd/proc/use_rcd(atom/A, mob/living/user) as num
	if(!allow_concurrent_building && op_claimed(src)) // an operation in progress claims the RCD
		to_chat(user, span_warning("\The [src] is busy finishing its current operation, be patient."))
		return FALSE

	var/list/rcd_results = A.rcd_values(user, src, TYPE_TABLE_GET(src, rcd_modes)[mode_index])
	// start
	if(rcd_results == 1)
		return FALSE
	// end
	if(!rcd_results)
		to_chat(user, span_warning("\The [src] blinks a red light as you point it towards \the [A], indicating \
		that it won't work. Try changing the mode, or use it on something else."))
		return FALSE
	if(!can_afford(rcd_results[RCD_VALUE_COST]))
		to_chat(user, span_warning("\The [src] lacks the required material to start."))
		return FALSE

	play_sfx(src, SFX_MACHINES_CLICK)

	var/output_envelope = power_output_envelope(rcd_results[RCD_VALUE_COST])
	var/true_delay = rcd_results[RCD_VALUE_DELAY] * tooling_of(src).speed / output_envelope

	var/datum/beam/rcd_beam = null
	if(ranged)
		var/atom/movable/beam_origin = user // This is needed because mecha pilots are inside an object and the beam won't be made if it tries to attach to them..
		if(!isturf(beam_origin.loc))
			beam_origin = user.loc
		rcd_beam = beam_origin.Beam(A, icon_state = "rped_upgrade", time = max(true_delay, 5))

	perform_effect(A, true_delay)
	var/datum/op_result/started = perform_op(user, src, allow_concurrent_building ? "build_concurrent" : "build", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("target" = A, "delay" = true_delay, "rcd_results" = rcd_results, "output_envelope" = output_envelope, "beam" = rcd_beam))
	if(!started || (started.outcome & ACT_REFUSED))
		use_rcd_interrupted(A, rcd_beam)
	return FALSE

/obj/item/rcd/proc/build_delay(datum/act/op/A) as num
	return A.arg("delay")

/obj/item/rcd/proc/use_rcd_cancelled(datum/act/op/A) as null
	use_rcd_interrupted(A.arg("target"), A.arg("beam"))

/// The operation stopped (they moved, or it never started): kill the beam and the effect.
/obj/item/rcd/proc/use_rcd_interrupted(atom/A, datum/beam/rcd_beam) as null
	if(!QDELETED(rcd_beam))
		rcd_beam.End()
	if(A)
		cleanup_effect(A)

/obj/item/rcd/proc/use_rcd_timed_done(datum/act/op/op_act) as num
	var/atom/A = op_act.arg("target")
	var/mob/living/user = op_act.actor
	var/list/rcd_results = op_act.arg("rcd_results")
	var/output_envelope = op_act.arg("output_envelope")
	var/datum/beam/rcd_beam = op_act.arg("beam")
	if(!QDELETED(rcd_beam))
		rcd_beam.End()
	if(QDELETED(A)) // the target went while the work ran
		return OP_FAILED
	// Doing another check in case we lost matter during the delay for whatever reason.
	if(!can_afford(rcd_results[RCD_VALUE_COST] * output_envelope))
		to_chat(user, span_warning("\The [src] lacks the required material to finish the operation."))
		cleanup_effect(A)
		return OP_FAILED
	if(A.rcd_act(user, src, rcd_results[RCD_VALUE_MODE]))
		consume_resources(rcd_results[RCD_VALUE_COST] * output_envelope)
		record_enhanced_output(rcd_results[RCD_VALUE_COST], output_envelope)
		play_sfx(A, SFX_ITEMS_DECONSTRUCT)
		cleanup_effect(A)
		return OP_OK
	return OP_FAILED

// RCD variants.

// This one starts full.
TYPE_TABLE(/obj/item/rcd/loaded, rcd_start_loaded, TRUE)

// This one makes cooler walls by using an alternative material.
/obj/item/rcd/shipwright
	name = "shipwright's rapid construction device"
	desc = "A device used to rapidly build and deconstruct. This version creates a stronger variant of wall, often \
	used in the construction of hulls for starships. Reload with compressed matter cartridges."
	material_to_use = MAT_STEELHULL

TYPE_TABLE(/obj/item/rcd/shipwright/loaded, rcd_start_loaded, TRUE)

/obj/item/rcd/advanced
	name = "advanced rapid construction device"
	desc = "A device used to rapidly build and deconstruct. This version works at a range, builds faster, and has a much larger capacity. \
	Reload with compressed matter cartridges."
	icon_state = "adv_rcd"
	ranged = TRUE
	max_stored_matter = RCD_MAX_CAPACITY * 3 // Three times capacity.

CAPABILITIES(/obj/item/rcd/advanced)
	configure(item_tooling(speed = 0.5))

TYPE_TABLE(/obj/item/rcd/advanced/loaded, rcd_start_loaded, TRUE)

// Electric RCDs.
// Currently just a base for the mounted RCDs.
// Currently there isn't a way to swap out the cells.
// One could be added if there is demand to do so.
/obj/item/rcd/electric
	name = "electric rapid construction device"
	desc = "A device used to rapidly build and deconstruct. It runs directly off of electricity, no matter cartridges needed."
	icon_state = "electric_rcd"
	var/obj/item/cell/cell = null
	var/make_cell = TRUE as num // If false, initialize() won't spawn a cell for this.
	var/electric_cost_coefficent = 83.33 as num // Higher numbers make it less efficent. 86.3... means it should matche the standard RCD capacity on a 10k cell.

CAPABILITIES(/obj/item/rcd/electric)
	owns_one(nameof(cell), /obj/item/cell, starts = when(nameof(make_cell), /obj/item/cell/high))


/obj/item/rcd/electric/get_cell()
	RETURN_TYPE(/obj/item/cell)
	return cell

/obj/item/rcd/electric/power_output_envelope(amount as num)
	var/obj/item/cell/power_cell = get_cell()
	return power_cell ? power_cell.material_output_envelope(amount * electric_cost_coefficent, 1.4) : 1

/obj/item/rcd/electric/record_enhanced_output(amount as num, output_envelope as num)
	get_cell()?.material_record_enhanced_output(amount * electric_cost_coefficent, output_envelope)

/obj/item/rcd/electric/can_afford(amount as num) // This makes it so borgs won't drain their last sliver of charge by mistake, as a bonus.
	var/obj/item/cell/cell = get_cell()
	if(cell)
		return cell.check_charge(amount * electric_cost_coefficent)
	return FALSE

/obj/item/rcd/electric/consume_resources(amount as num)
	if(!can_afford(amount))
		return FALSE
	var/obj/item/cell/cell = get_cell()
	return cell.checked_use(amount * electric_cost_coefficent)

/obj/item/rcd/electric/display_resources()
	var/obj/item/cell/cell = get_cell()
	if(cell)
		return "The power source connected to \the [src] has a charge of [cell.percent()]%."
	return "It lacks a source of power, and cannot function."

// 'Mounted' RCDs, used for borgs/RIGs/Mechas, all of which use their cells to drive the RCD.
/obj/item/rcd/electric/mounted
	name = "mounted electric rapid construction device"
	desc = "A device used to rapidly build and deconstruct. It runs directly off of electricity from an external power source."
	make_cell = FALSE

/obj/item/rcd/electric/mounted/get_cell()
	return get_external_power_supply()

/obj/item/rcd/electric/mounted/proc/get_external_power_supply() as /obj/item/cell
	if(isrobot(loc)) // In a borg.
		var/mob/living/silicon/robot/R = loc
		return R.cell
	if(istype(loc, /obj/item/rig_module)) // In a RIG.
		var/obj/item/rig_module/module = loc
		if(module.holder) // Is it attached to a RIG?
			return module.holder.cell
	if(istype(loc, /obj/item/mecha_parts/mecha_equipment)) // In a mech.
		var/obj/item/mecha_parts/mecha_equipment/ME = loc
		if(ME.chassis) // Is the part attached to a mech?
			return ME.chassis.cell
	return null

// RCDs for borgs.
/obj/item/rcd/electric/mounted/borg
	can_remove_rwalls = TRUE
	desc = "A device used to rapidly build and deconstruct. It runs directly off of electricity, drawing directly from your cell."
	electric_cost_coefficent = 41.66 // Twice as efficent, out of pity.

CAPABILITIES(/obj/item/rcd/electric/mounted/borg)
	configure(item_tooling(speed = 0.5))

/obj/item/rcd/electric/mounted/borg/swarm
	can_remove_rwalls = FALSE
	name = "Rapid Assimilation Device"
	ranged = TRUE
	material_to_use = MAT_STEELHULL

CAPABILITIES(/obj/item/rcd/electric/mounted/borg/swarm)
	configure(item_tooling(speed = 0.7))

/obj/item/rcd/electric/mounted/borg/lesser
	can_remove_rwalls = FALSE

// RCDs for RIGs.
/obj/item/rcd/electric/mounted/rig

// RCDs for Mechs.
/obj/item/rcd/electric/mounted/mecha
	ranged = TRUE

CAPABILITIES(/obj/item/rcd/electric/mounted/mecha)
	configure(item_tooling(speed = 0.5))

// Infinite use RCD for debugging/adminbuse.
/obj/item/rcd/debug
	name = "self-repleshing rapid construction device"
	desc = "An RCD that appears to be plated with gold. For some reason it also seems to just \
	be vastly superior to all other RCDs ever created, possibly due to it being colored gold."
	icon_state = "debug_rcd"
	ranged = TRUE
	can_remove_rwalls = TRUE
	allow_concurrent_building = TRUE

/obj/item/rcd/debug/can_afford(amount as num)
	return TRUE

/obj/item/rcd/debug/consume_resources(amount as num)
	return TRUE

CAPABILITIES(/obj/item/rcd/debug)
	configure(item_tooling(speed = 0.25))
	op("debug_rcd_refuse_ammo", item(/obj/item/rcd_ammo), label("Load"), then(PROC_REF(debug_rcd_refuse_ammo)))

/// Old attackby: refuses cartridges; anything else falls through to the RCD's loading.
/obj/item/rcd/debug/proc/debug_rcd_refuse_ammo(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("\The [src] makes its own material, no need to add more."))
	return OP_PASS

/obj/item/rcd/debug/display_resources()
	return "It has UNLIMITED POWER!"

MATERIAL_MIX(/obj/item/rcd_ammo, list(DEFAULT_WALL_MATERIAL = 30000,MAT_GLASS = 15000))
// Ammo for the (non-electric) RCDs.
/obj/item/rcd_ammo
	name = "compressed matter cartridge"
	desc = "Highly compressed matter for the RCD."
	icon = 'icons/obj/ammo.dmi'
	icon_state = "rcd"
	item_state = "rcdammo"
	w_class = ITEMSIZE_SMALL
	var/remaining = RCD_MAX_CAPACITY / 0.75 as num

MATERIAL_MIX(/obj/item/rcd_ammo/large, list(DEFAULT_WALL_MATERIAL = 30000,MAT_GLASS = 15000))
/obj/item/rcd_ammo/large
	name = "high-capacity matter cartridge"
	desc = "Do not ingest."
	remaining = RCD_MAX_CAPACITY * 2

// === merged from RCD_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/obj/item/rcd
	icon = 'icons/obj/tools_vr.dmi'
	icon_state = "rcd"
	item_state = "rcd"
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_vr.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_vr.dmi',
	)
	var/list/effects //: list(/obj/effect)

	var/static/image/radial_image_airlock = image(icon = 'icons/mob/radial.dmi', icon_state = "airlock")
	var/static/image/radial_image_decon = image(icon= 'icons/mob/radial.dmi', icon_state = "delete")
	var/static/image/radial_image_grillewind = image(icon = 'icons/mob/radial.dmi', icon_state = "grillewindow")
	var/static/image/radial_image_floorwall = image(icon = 'icons/mob/radial.dmi', icon_state = "wallfloor")

CAPABILITIES(/obj/item/rcd)
	configure(movable_motion(throw_range = 5, throw_speed = 1))
	configure(item_handling(preserve = TRUE))
	configure(item_thrown(force = 10))
	configure(item_combat(force = 10))
	configure(item_sounds(drop = SFX_ITEMS_DROP_GUN, pickup = SFX_ITEMS_PICKUP_GUN))
	emag(then(PROC_REF(on_emag)), powered = FALSE)
	owns_many(nameof(effects))
	// An operation on the target: its beam shows while it runs. The RCD is claimed meanwhile (the concurrent kind is not).
	op("build", ai(), claims(CLAIM_TARGET), takes("target", "delay", "rcd_results", "output_envelope", "beam"), wait(PROC_REF(build_delay), keeps = HELD | TARGET_PRESENT | ALIVE | STAY), on_interrupt(PROC_REF(use_rcd_cancelled)), then(PROC_REF(use_rcd_timed_done)))
	op("build_concurrent", ai(), takes("target", "delay", "rcd_results", "output_envelope", "beam"), wait(PROC_REF(build_delay), keeps = HELD | TARGET_PRESENT | ALIVE | STAY), on_interrupt(PROC_REF(use_rcd_cancelled)), then(PROC_REF(use_rcd_timed_done)))
	op("rcd_item", item(/obj/item), label("Load"), then(PROC_REF(rcd_item)))
	op("rcd_self", in_hand(), label("Select mode"),
		asks(/datum/prompt/choice, fields = list("choices" = computed(PROC_REF(rcd_mode_choices)), "anchor" = computed(PROC_REF(rcd_mode_anchor)), "radius" = 42, "tooltips" = TRUE, "radial" = TRUE, "autopick_single_option" = TRUE, "timeout" = 0), step = "mode"),
		asks(/datum/prompt/choice/rcd_option_review, fields = list("choices" = computed(PROC_REF(rcd_girder_choices)), "anchor" = computed(PROC_REF(rcd_ring_anchor)), "require_near" = TRUE, "tooltips" = TRUE), step = "girder", when_proc = PROC_REF(rcd_mode_is_walls), optional = TRUE),
		asks(/datum/prompt/choice/rcd_option_review, fields = list("choices" = computed(PROC_REF(rcd_wall_frame_choices)), "anchor" = computed(PROC_REF(rcd_ring_anchor)), "require_near" = TRUE, "tooltips" = TRUE), step = "frame", when_proc = PROC_REF(rcd_mode_is_wallframes), optional = TRUE),
		asks(/datum/prompt/choice/rcd_option_review, fields = list("choices" = computed(PROC_REF(rcd_turret_choices)), "anchor" = computed(PROC_REF(rcd_ring_anchor)), "require_near" = computed(PROC_REF(rcd_ring_near)), "tooltips" = TRUE), step = "faction", when_proc = PROC_REF(rcd_mode_is_turrets), optional = TRUE),
		then(PROC_REF(rcd_self)))
	op("close", topic("close"), then(PROC_REF(topic_close)))
	op("access", topic("access", arg("access", schema_text(16), optional = TRUE)), then(PROC_REF(topic_access)))
	derives(nameof(stored_matter), PROC_REF(starting_matter))

// Ammo for the (non-electric) RCDs.
/obj/item/rcd_ammo
	name = "compressed matter cartridge"
	desc = "Highly compressed matter for the RCD."
	icon = 'icons/obj/tools_vr.dmi'
	icon_state = "rcdammo"
	item_state = "rcdammo"
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_vr.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_vr.dmi',
	)

TYPE_TABLE_DECLARE_AS(/obj/item/rcd, rcd_start_loaded, as num, FALSE)

/// A loaded RCD starts full (derives(), at init).
/obj/item/rcd/proc/starting_matter() as num
	return TYPE_TABLE_GET(src, rcd_start_loaded) ? max_stored_matter : stored_matter


/// The charge level shown, 0..10, by how full the matter store is.
/obj/item/rcd/proc/matter_level() as num
	return max_stored_matter ? clamp(round((stored_matter / max_stored_matter) * 10, 1), 0, 10) : 0

/// Whether the look shows the matter store (an electric RCD runs off a cell and draws none).
/obj/item/rcd/proc/shows_matter() as num
	return TRUE

/obj/item/rcd/draw(datum/look/look)
	..()
	if(!shows_matter())
		return
	var/level = matter_level()
	look.state("[initial(icon_state)][level ? "" : "_empty"]")
	look.overlay("[initial(icon_state)]_charge[level]")

/obj/item/rcd/proc/perform_effect(atom/A, time_taken) as null
	rel_add(src, nameof(effects), new /obj/effect/constructing_effect(get_turf(A), time_taken, TYPE_TABLE_GET(src, rcd_modes)[mode_index]), A)

/obj/item/rcd/proc/cleanup_effect(atom/A) as null
	if(A in effects)
		rel_add(src, nameof(effects), null, A) // drops the key and disposes of (deletes) the owned effect

/obj/item/rcd/proc/check_menu(mob/living/user) as num
	if(!istype(user))
		return FALSE
	if(user.incapacitated() || !user.Adjacent(src))
		return FALSE
	return TRUE

// Mounted one is more complex
/obj/item/rcd/electric/mounted/rig/check_menu(mob/living/user)
	if(!istype(user))
		world.log << "One"
		return FALSE
	if(user.incapacitated())
		world.log << "Two"
		return FALSE

	var/obj/item/rig_module/device/D = loc
	if(!istype(D) || !D?.holder?.wearer() == user)
		world.log << "Three"
		return FALSE

	return TRUE

//////////////////
/obj/item/rcd/electric/shows_matter()
	return FALSE

/obj/item/rcd/shipwright
	icon_state = "swrcd"
	item_state = "ircd"
	can_remove_rwalls = TRUE
	make_rwalls = TRUE

//////////////////
/obj/item/rcd_ammo/examine(mob/user)
	. = ..()
	. += display_resources()

// Used to show how much stuff (matter units, cell charge, etc) is left inside.
/obj/item/rcd_ammo/proc/display_resources() as text
	return "It currently holds [remaining]/[initial(remaining)] matter-units."

//////////////////
// start
/obj/effect/constructing_effect
	icon = 'icons/effects/effects_rcd.dmi'
	icon_state = ""
	plane = TURF_PLANE
	layer = ABOVE_TURF_LAYER
	anchored = TRUE
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT

CAPABILITIES(/obj/effect/constructing_effect)
	param(nameof(rcd_delay), pos = 1)
	param(nameof(rcd_status), pos = 2, apply = PROC_REF(animate_build))

/// The build's delay and status (its constructor params).
/obj/effect/constructing_effect/var/rcd_delay //: num|null
/obj/effect/constructing_effect/var/rcd_status //: num|text|null

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm).
/obj/effect/constructing_effect/proc/animate_build(status) as null
	start_animation(rcd_delay, status)

/// Plays the construction animation for `delay` (shorter states for faster work), then the end animation.
/obj/effect/constructing_effect/proc/start_animation(delay as num, status) as null
	set_icon_state("rcd")
	if (delay < 1 SECOND)
		set_icon_state(icon_state + ("_shortest"))
	else if (delay < 2 SECONDS)
		set_icon_state(icon_state + ("_shorter"))
	else if (delay < 3.7 SECONDS)
		set_icon_state(icon_state + ("_short"))
	if (status == RCD_DECONSTRUCT)
		set_icon_state(icon_state + ("_reverse"))
	after(src, delay, PROC_REF(end_animation), with = list(status))

/obj/effect/constructing_effect/proc/end_animation(status) as null
	if (status == RCD_DECONSTRUCT)
		set_icon_state("rcd_end_reverse")
	else
		set_icon_state("rcd_end")
	after(src, 1.5 SECONDS, PROC_REF(end))

/obj/effect/constructing_effect/proc/end() as null
	consume(src)
// end

/// The index of `mode` in this RCD's modes, or 0 when it has no such mode.
/obj/item/rcd/proc/rcd_mode_index(mode as text) as num
	var/list/modes /*: list(text) */ = TYPE_TABLE_GET(src, rcd_modes)
	return modes.Find(mode)
