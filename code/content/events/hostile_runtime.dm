/datum/event/hostile_runtime
	var/tmp/area/picked_area
	/// Relation list (REL_LIST): the airlocks this event bolts.
	var/list/obj/machinery/door/airlock/target_airlocks

	var/static/list/excluded = list( //: list(path)
		/area/shuttle,
		/area/crew_quarters,
		/area/holodeck,
		/area/construction,
		/area/engineering/engine_room,
		/area/engineering/engine_monitoring,
		/area/engineering/gravgen,
		/area/maintenance,
		/area/rnd/test_area,
		/area/rnd/outpost,
		/area/solar
	)

	var/electrify = FALSE as num
	var/releaseWhen as num|null

/datum/event/hostile_runtime/setup()
	var/list/area/affected_areas = get_station_areas(excluded)

	var/area/selected_area = pick(affected_areas)
	picked_area = selected_area
	for(var/obj/machinery/door/airlock/airlock in picked_area())
		if(airlock.electrified && !airlock.power_systems_on())
			continue
		rel_add(src, nameof(target_airlocks), airlock)

	if(!picked_area())
		log_game("Hostile Runtime event: No areas was chosen!")
		kill()
		return
	else
		log_game("Hostile Runtime event: [picked_area()] as chosen. Locking down.")
		log_and_message_admins("Hostile Runtime event: [picked_area()] was picked. Bolting airlocks.", null)

	set_announceWhen(rand(75, 105) SECONDS)
	releaseWhen = rand(60, 90) SECONDS

	set_endWhen(releaseWhen+2)

/datum/event/hostile_runtime/announce()
	GLOB.global_announcer.autosay("[pick("Gr3y.T1d3 virus","Malignant trojan")] detected in [picked_area()]. [severity == EVENT_LEVEL_MODERATE ? "Damage partially mitigated." : ""]", "Firewall Subroutines", DEPARTMENT_ENGINEERING)

/datum/event/hostile_runtime/start()
	switch(severity)
		if(EVENT_LEVEL_MODERATE)
			for(var/obj/machinery/door/airlock/door in target_airlocks)
				if(prob(50))
					set_bolted(door, TRUE)
					hold(door, STAT_AICONTROLDISABLED, null, SRC_ROUND_EVENT)
					if(prob(75))
						door.electrify(-1)
		if(EVENT_LEVEL_MAJOR)
			for(var/obj/machinery/door/airlock/door in target_airlocks)
				set_bolted(door, TRUE)
				hold(door, STAT_AICONTROLDISABLED, null, SRC_ROUND_EVENT)
				door.electrify(-1)

/// Accessor for the picked_area var.
/datum/event/hostile_runtime/proc/picked_area() as /area
	return picked_area

CAPABILITIES(/datum/event/hostile_runtime)
	ref_many(nameof(target_airlocks))
