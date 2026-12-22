/obj/effect/anomaly/dimensional
	name = "dimensional anomaly"
	icon_state = "dimensional"
	anomaly_core_type = /obj/item/assembly/signaler/anomaly/dimensional
	lifespan = ANOMALY_COUNTDOWN_TIMER * 20
	move_chance = 0
	danger_mult = 0.8
	/// Range of effect, if left alone anomaly will convert a 2(range)+1 squared area.
	var/range = 3 as num
	/// Relation list view: turfs this anomaly will try to transform before relocating
	var/list/turf/target_turfs
	/// Current anomaly 'theme', dictates what tiles to create.
	var/datum/dimension_theme/theme
	/// How many times we can still teleport. Delete self if it hits 0 and we try to teleport. If immortal, will simply stay where it is
	var/teleports_left //: num|null
	/// Minimum teleports it will do before going away permanently
	var/minimum_teleports = 1 as num
	/// Maximum teleports it will do before going away permanently
	var/maximum_teleports = 4 as num

CAPABILITIES(/obj/effect/anomaly/dimensional)
	owns_one(nameof(theme), /datum/dimension_theme)
	rolls(nameof(teleports_left), PROC_REF(roll_teleports))
	ref_many(nameof(target_turfs))
	setup(PROC_REF(start_pulsing))

/obj/effect/anomaly/dimensional/proc/start_pulsing() as null
	animate(src, transform = matrix()*0.85, time = 3, loop = -1)
	animate(transform = matrix(), time = 3, loop = -1)

/// The anomaly's overlay, and the effect of its current theme over it.
/obj/effect/anomaly/dimensional/draw(datum/look/look)
	..()
	look.overlay(look_appearance('icons/effects/effects.dmi', "dimensional_overlay"))
	if(theme)
		look.overlay(look_overlay_image(theme.icon, theme.icon_state, layer = FLOAT_LAYER - 1, appearance_flags = appearance_flags | RESET_TRANSFORM, blend_mode = BLEND_INSET_OVERLAY))

/obj/effect/anomaly/dimensional/anomalyEffect(seconds_per_tick as num)
	. = ..()
	transmute_area()

/obj/effect/anomaly/dimensional/proc/transmute_area() as null
	if(!theme)
		prepare_area()
	if(stats)
		return
	if(!length(target_turfs))
		if(teleports_left <= 0 && !immortal)
			detonate()
			return
		set_teleports_left(teleports_left - 1)
		relocate()
		return

	var/turf/affected_turf = LAZYACCESS(target_turfs, 1)
	theme.apply_theme(affected_turf, show_effect = TRUE)
	rel_remove(src, nameof(target_turfs), affected_turf)

/obj/effect/anomaly/dimensional/proc/prepare_area(new_theme_path as text) as null
	if(!new_theme_path)
		new_theme_path = pick(subtypesof(/datum/dimension_theme))

	rel_set(src, nameof(theme), new new_theme_path)

	rel_clear(src, nameof(target_turfs))
	for(var/turf/turf in spiral_range_turfs(range, src))
		if(theme.can_convert(turf))
			rel_add(src, nameof(target_turfs), turf)

/obj/effect/anomaly/dimensional/proc/relocate() as null
	var/datum/anomaly_placer/placer = new()
	var/area/new_area = placer.find_valid_area()
	var/turf/new_turf = placer.find_valid_turf(new_area)

	var/datum/announcement/priority/announcement = new/datum/announcement/priority()
	announcement.Announce("Dimensional instability relocated. Expected location: [new_area.name].", "Anomaly Alert", ANNOUNCER_MSG_DIMENSIONAL_ANOM)
	src.forceMove(new_turf)
	prepare_area()

/obj/effect/anomaly/dimensional/detonate()
	consume(src)

/obj/effect/temp_visual/transmute_tile_flash
	icon = 'icons/effects/effects.dmi'
	icon_state = "shieldsparkles"
	duration = 3

/obj/effect/anomaly/dimensional/anomalyPulse()
	if(!..())
		return

	switch(stats.severity)
		if(0 to 15)
			fx_sparks(src, 3)
		if(16 to 33)
			pulse_change(2)
		if(34 to 65)
			pulse_change(4)
		else
			pulse_change(8)

/obj/effect/anomaly/dimensional/proc/pulse_change(count as num) as null
	var/turf/turf
	if(!LAZYLEN(target_turfs))
		return

	for(var/i in 1 to count)
		turf = DEFAULTPICK(target_turfs, null)
		if(theme.can_convert(turf))
			theme.apply_theme(turf, show_effect = TRUE)

/// Rolled before init (rolls()): how many times it teleports.
/obj/effect/anomaly/dimensional/proc/roll_teleports(datum/roller/R) as num
	return R.number(minimum_teleports, maximum_teleports)
