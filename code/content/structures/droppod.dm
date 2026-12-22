/obj/structure/drop_pod
	name = "drop pod"
	desc = "Standard Commonwealth drop pod. There are file marks where the serial number should be, however."
	icon = 'icons/obj/structures/droppod.dmi'
	icon_state = "pod"
	density = TRUE
	anchored = TRUE

	var/polite = FALSE as num // polite ones don't violently murder everything
	var/finished = FALSE as num
	var/datum/gas_mixture/pod_air/air


CAPABILITIES(/obj/structure/drop_pod)
	setup(PROC_REF(load_and_fall))
	owns_one(nameof(air), /datum/gas_mixture/pod_air, starts = /datum/gas_mixture/pod_air, starts_args = NO_LOC)
	op("use_wrench", tool(TOOL_WRENCH), wait(10 SECONDS), needs(req(PROC_REF(is_finished))), begins(MSG(drop_pod/breaking_down)), then(PROC_REF(wrench_act_done)))
	op("open", hand(), label("Open"), then(PROC_REF(interaction_open)))
	param(nameof(cargo_at_make), pos = 1, keep = FALSE)
	param(nameof(auto_open), pos = 2)

/obj/structure/drop_pod/polite
	polite = TRUE

/// What the pod carries down, and whether it opens by itself (its constructor params).
/obj/structure/drop_pod/var/tmp/atom/movable/cargo_at_make
/obj/structure/drop_pod/var/auto_open = FALSE as num

/// Setup: a pod with cargo falls.
/obj/structure/drop_pod/proc/load_and_fall() as null
	if(cargo_at_make)
		cargo_at_make.forceMove(src) // helo
		podfall(auto_open)


/obj/structure/drop_pod/proc/podfall(auto_open as num) as null
	var/turf/T = get_turf(src)
	if(!T)
		WARNING("Drop pod wasn't spawned on a turf")
		return

	moveToNullspace()
	set_icon_state("[initial(icon_state)]_falling")

	// Show warning on 3x3 area centred on our drop spot
	var/list/turfs_nearby /*: list(/turf) */ = block(get_step(T, SOUTHWEST), get_step(T, NORTHEAST))
	for(var/turf/TN in turfs_nearby)
		new /obj/effect/temporary_effect/shuttle_landing(TN)

	after(src, 4 SECONDS, PROC_REF(do_fall), with = list(auto_open, T))

/obj/structure/drop_pod/proc/do_fall(auto_open, turf/T) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	// Wheeeeeee
	set_plane(ABOVE_PLANE)
	set_pixel_y(300)
	set_alpha(0)
	forceMove(T)
	play_sfx(T, SFX_EFFECTS_DROPPOD)
	animate(src, pixel_y = 0, time = 3 SECONDS, easing = SINE_EASING|EASE_OUT)
	animate(src, alpha = 255, time = 1 SECOND, flags = ANIMATION_PARALLEL)
	filters += filter(type="drop_shadow", x=-64, y=100, size=10)
	animate(filters[filters.len], x=0, y=0, size=0, time=3 SECONDS, flags=ANIMATION_PARALLEL, easing=SINE_EASING|EASE_OUT)
	after(src, 2 SECONDS, PROC_REF(after_fall), with = list(auto_open, T))

/obj/structure/drop_pod/proc/after_fall(auto_open, turf/T) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	new /obj/effect/effect/smoke(T)
	T.hotspot_expose(900)
	after(src, 1 SECOND, PROC_REF(on_impact), with = list(auto_open, T))

/obj/structure/drop_pod/proc/on_impact(auto_open, turf/T) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	filters = null

	// CRONCH
	play_sfx(src, SFX_EFFECTS_METEORIMPACT, 1.25)
	if(!polite)
		for(var/atom/A in exterior_seen(1, T))
			if(A == src)
				continue
			A.ex_act(2)
	else
		for(var/turf/simulated/floor/F in exterior_seen(1, T))
			F.burn_tile(900)

	for(var/obj/O in turf_contents_of_type(T, /obj))
		if(O == src)
			continue
		destroyed(O)
	for(var/mob/living/L in turf_contents_of_type(T, /mob/living))
		L.gib()

	// Landed! Simmer
	set_plane(initial(plane))
	set_icon_state("[initial(icon_state)]")

	if(auto_open)
		after(src, 2 SECONDS, PROC_REF(open_pod), with = list(TRUE))
	else
		for(var/mob/M in contents_of(src))
			to_chat(M, span_danger("You've landed! Open the hatch if you think it's safe! \The [src] has enough air to last for a while..."), type = MESSAGE_TYPE_INFO)

/obj/structure/drop_pod/proc/open_pod(dropped) as null
	if(dropped)
		visible_message("\The [src] pops open!")
	if(finished)
		return
	set_icon_state("[initial(icon_state)]_open")
	play_sfx(src, SFX_EFFECTS_MAGNETCLAMP)
	for(var/atom/movable/AM in contents_of(src))
		AM.forceMove(loc)
		AM.set_dir(SOUTH) // cus
	rel_clear(src, nameof(air))
	set_finished(TRUE)

/obj/structure/drop_pod/proc/interaction_open(datum/act/op/A) as num
	var/mob/living/user = A.actor
	if(istype(user) && (Adjacent(user) || (is_in_holder(user, src))) && !user.incapacitated())
		if(finished)
			to_chat(user, span_warning("Nothing left to do with it now. Maybe you can break it down into materials."))
		else
			open_pod()
			act_message(user, src, MSG_SELF(span_infoplain("You open %T%!")), MSG_OTHERS(span_infoplain(span_bold("%U%") + " opens %T%!")))
	return TRUE

MSG_DEF_SELF(drop_pod/not_opened, span_warning("%T% hasn't been opened yet. Do that first."))
MSG_DEF_SELF(drop_pod/breaking_down, span_notice("You start breaking down %T%."))

/obj/structure/drop_pod/proc/is_finished(datum/act/op/A) /*returns: path*/
	return (finished) ? null : MSG(drop_pod/not_opened)

/obj/structure/drop_pod/proc/wrench_act_done(datum/act/op/A) as null
	var/obj/item/O = A.held
	playsound(A.actor, sounds_of(O).use, 50, 1)
	replace_with(src, /obj/item/stack/material/plasteel, 10)

/obj/structure/drop_pod/return_air()
	return return_air_for_internal_lifeform()

/obj/structure/drop_pod/return_air_for_internal_lifeform()
	return air

// This is about 0.896m^3 of atmosphere, which is enough to last for quite a while.
// was XGM /datum/gas_mixture subtype with `total_moles =` and
// `gas = list(...)`. LINDA stores gases in `gases[/datum/gas/X][MOLES]` and
// total_moles is computed. Re-shape as adjust_gas calls in New().
/datum/gas_mixture/pod_air
	initial_volume = 2500

/datum/gas_mixture/pod_air/New()
	. = ..()
	heat_set(src, T20C) // arena default is TCMB; set the intended initial temperature
	adjust_gas(GAS_O2, 21) // literal "oxygen" doesn't match LINDA gas IDs; GAS_O2 is "o2"
	adjust_gas(GAS_N2, 79)
