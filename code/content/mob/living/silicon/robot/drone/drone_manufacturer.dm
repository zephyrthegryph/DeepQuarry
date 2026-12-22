/proc/count_drones() as num
	var/drones = 0
	for(var/mob/living/silicon/robot/drone/D in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		drones++
	return drones

/obj/machinery/drone_fabricator
	name = "drone fabricator"
	desc = "A large automated factory for producing maintenance drones."
	appearance_flags = 0

	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE

	var/fabricator_tag = "Upper Level" as text
	var/drone_progress = 0 as num
	var/produce_drones = 2 as num
	var/time_last_drone = 0 as num
	time_last_drone = 500
	var/drone_type = /mob/living/silicon/robot/drone //: path|null

	icon = 'icons/obj/machines/drone_fab.dmi'
	icon_state = "drone_fab_idle"

/obj/machinery/drone_fabricator/derelict
	name = "construction drone fabricator"
	fabricator_tag = "Upper Level Construction"
	drone_type = /mob/living/silicon/robot/drone/construction

/obj/machinery/drone_fabricator/mining
	name = "mining drone fabricator"
	fabricator_tag = "Upper Level Mining"
	drone_type = /mob/living/silicon/robot/drone/mining

REGISTRY_MEMBERSHIP(/obj/machinery/drone_fabricator, REGISTRY_DRONE_FABRICATORS)

/obj/machinery/drone_fabricator/power_change()
	. = ..()
	if (power_lost())
		set_icon_state("drone_fab_nopower")

// Its periodic work: work_step() while it is started (code/library/machine/started_work.dm).
CAPABILITIES(/obj/machinery/drone_fabricator)
	configure(uses_power(idle = 20, active = 5000))
	started_work(step = PROC_REF(work_step), starts = PROC_REF(step_start_condition))

/obj/machinery/drone_fabricator/proc/work_step(datum/act/timer/A) as num
	// Readiness is a timestamp, not continuous simulation. The old implementation
	// polled forever after reaching 100% and was the single most expensive idle
	// machine in destructive-round profiles.
	update_drone_progress()
	return PROCESS_KILL

/obj/machinery/drone_fabricator/proc/update_drone_progress() as num
	if(ticker_current_state() < GAME_STATE_PLAYING || !produce_drones)
		return drone_progress
	if(power_lost())
		set_icon_state("drone_fab_nopower")
		return drone_progress
	var/was_ready = drone_progress >= 100
	set_drone_progress(clamp(round(((world.time - time_last_drone) / CONFIG_GET(number/drone_build_time)) * 100), 0, 100))
	set_icon_state(drone_progress >= 100 ? "drone_fab_idle" : "drone_fab_active")
	if(!was_ready && drone_progress >= 100)
		visible_message("\The [src] voices a strident beep, indicating a drone chassis is prepared.")
	return drone_progress

/obj/machinery/drone_fabricator/examine(mob/user)
	. = ..()
	update_drone_progress()
	if(produce_drones && drone_progress >= 100 && isobserver(user) && CONFIG_GET(flag/allow_drone_spawn) && count_drones() < CONFIG_GET(number/max_maint_drones))
		. += "<br><B>A drone is prepared. Select 'Join As Drone' from the Ghost tab to spawn as a maintenance drone.</B>"

/obj/machinery/drone_fabricator/proc/create_drone(client/player) as /mob/living/silicon/robot/drone
	update_drone_progress()

	if(power_lost())
		return

	if(!produce_drones || !CONFIG_GET(flag/allow_drone_spawn) || count_drones() >= CONFIG_GET(number/max_maint_drones))
		return

	if(player && !isobserver(player.mob))
		return

	visible_message("\The [src] churns and grinds as it lurches into motion, disgorging a shiny new drone after a few moments.")
	flick("h_lathe_leave",src)
	set_drone_progress(0)

	STAMP(src, time_last_drone, CLOCK_WORLD)
	work_start(src)

	var/mob/living/silicon/robot/drone/new_drone = new drone_type(get_turf(src))
	if(player)
		announce_ghost_joinleave(player, 0, "They have taken control over a maintenance drone.")
		if(player.mob && player.mob.mind) player.mob.mind.reset()
		new_drone.transfer_personality(player)

	return new_drone

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/drone_fabricator/step_start_condition()
	return TRUE // its readiness timestamp
