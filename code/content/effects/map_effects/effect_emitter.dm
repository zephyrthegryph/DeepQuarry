// Creates effects like smoke clouds every so often.
/obj/effect/map_effect/interval/effect_emitter
	var/datum/effect/effect/system/effect_system = null
	var/effect_system_type = null /* Which effect system to attach. */ //: path|null

	var/effect_amount = 10 as num				// How many effect objects to create on each interval.  Note that there's a hard cap on certain effect_systems.
	var/effect_cardinals_only = FALSE as num	// If true, effects only move in GLOB.cardinal directions.
	var/effect_forced_dir = null		/* If set, effects emitted will always move in this direction. */ //: num|null

CAPABILITIES(/obj/effect/map_effect/interval/effect_emitter)
	setup(PROC_REF(attach_emitter_system))
	owns_one(nameof(effect_system), /datum/effect/effect/system, starts = nameof(effect_system_type), starts_args = NO_LOC)

/obj/effect/map_effect/interval/effect_emitter/proc/attach_emitter_system() as null
	if(effect_system)
		effect_system.attach(src)
		configure_effects()

/obj/effect/map_effect/interval/effect_emitter/proc/configure_effects() as null
	effect_system.set_up(effect_amount, effect_cardinals_only, src.loc, effect_forced_dir)

/obj/effect/map_effect/interval/effect_emitter/trigger()
	if(effect_system)
		configure_effects() // We do this every interval in case it changes.
		effect_system.start()
	..()

// Creates smoke clouds every so often.
/obj/effect/map_effect/interval/effect_emitter/smoke
	name = "smoke emitter"
	icon_state = "smoke_emitter"
	effect_system_type = /datum/effect/effect/system/smoke_spread

	interval_lower_bound = 1 SECOND
	interval_upper_bound = 1 SECOND
	effect_amount = 2

/obj/effect/map_effect/interval/effect_emitter/smoke/bad
	name = "bad smoke emitter"
	effect_system_type = /datum/effect/effect/system/smoke_spread/bad

/obj/effect/map_effect/interval/effect_emitter/smoke/fire
	name = "fire smoke emitter"
	effect_system_type = /datum/effect/effect/system/smoke_spread/fire

/obj/effect/map_effect/interval/effect_emitter/smoke/frost
	name = "frost smoke emitter"
	effect_system_type = /datum/effect/effect/system/smoke_spread/frost

/obj/effect/map_effect/interval/effect_emitter/smoke/shock
	name = "shock smoke emitter"
	effect_system_type = /datum/effect/effect/system/smoke_spread/shock

/obj/effect/map_effect/interval/effect_emitter/smoke/mist
	name = "mist smoke emitter"
	effect_system_type = /datum/effect/effect/system/smoke_spread/mist

// Makes sparks.
/obj/effect/map_effect/interval/effect_emitter/sparks
	name = "spark emitter"
	icon_state = "spark_emitter"

	interval_lower_bound = 3 SECONDS
	interval_upper_bound = 7 SECONDS

/obj/effect/map_effect/interval/effect_emitter/sparks/trigger()
	fx_sparks(src, effect_amount, effect_cardinals_only)
	..()

/obj/effect/map_effect/interval/effect_emitter/sparks/frequent
	effect_amount = 4			// Otherwise it caps out fast.
	interval_lower_bound = 1
	interval_upper_bound = 3 SECONDS

// Makes ""steam"" that looks like fire extinguisher water except it does nothing.
/obj/effect/map_effect/interval/effect_emitter/steam
	name = "steam emitter"
	icon_state = "smoke_emitter"
	effect_system_type = /datum/effect/effect/system/steam_spread

/obj/effect/map_effect/interval/effect_emitter/steam/less_frequent
	interval_lower_bound = 10 SECONDS
	interval_upper_bound = 30 SECONDS
