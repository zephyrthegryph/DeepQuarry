/datum/event/bluespace_locker
	var/tmp/obj/structure/closet/entry_point
	var/tmp/obj/structure/closet/exit_point
	var/static/list/area/excluded = list(
		/area/shuttle,
		/area/crew_quarters,
		/area/construction,
		/area/rnd/test_area,
		/area/solar
	)
	var/list/area/pickable_areas

CAPABILITIES(/datum/event/bluespace_locker)
	ref_one(nameof(entry_point), /obj/structure/closet)
	ref_one(nameof(exit_point), /obj/structure/closet)

/datum/event/bluespace_locker/setup()
	pickable_areas = get_station_areas(excluded)

	for(var/i in 1 to 15)
		if(entry_point())
			continue
		rel_set(src, nameof(entry_point), pick_locker(pickable_areas))
	for(var/i in 1 to 15)
		if(exit_point())
			continue
		rel_set(src, nameof(exit_point), pick_locker(pickable_areas, TRUE, TRUE))

	if(entry_point() && exit_point())
		set_announceWhen(rand(10 SECONDS, 2 MINUTES))
		set_endWhen(announceWhen + 1)
		return TRUE

	log_game("Bluespace Locker Event: Giving up after too many failures to pick valid candidates.")
	kill()
	return

/datum/event/bluespace_locker/proc/pick_locker(list/areas /*: list(/area) */, crates = FALSE as num, sealed = FALSE as num) as /obj/structure/closet
	var/area/picked_area = pick(areas)
	var/list/obj/structure/closet/valid_lockers = list()

	for(var/obj/structure/closet/closet in area_contents_of_type(picked_area, /obj/structure/closet))
		if((istype(closet, /obj/structure/closet/crate) && crates) || (istype(closet, /obj/structure/closet/walllocker) && crates))
			continue
		if(!closet.can_open() && sealed)
			continue
		valid_lockers.Add(closet)
		pickable_areas.Remove(picked_area)

	if(!isemptylist(valid_lockers))
		return pick(valid_lockers)
	return null

/datum/event/bluespace_locker/start()
	if(!entry_point() || !exit_point())
		return

	entry_point().connect_bluespace(list(exit_point()))
	exit_point().connect_bluespace(list(entry_point()))

	log_and_message_admins("Bluespace lockers linked. Entry: [get_area(entry_point())] Exit: [get_area(exit_point())]", null)

/datum/event/bluespace_locker/announce()
	GLOB.command_announcement.Announce("Bluespace anomaly detected near [station_name()]. Possible location, [get_area(pick(entry_point(), exit_point()))].", "Anomaly Alert")

/// Accessor for the entry_point var.
/datum/event/bluespace_locker/proc/entry_point() as /obj/structure/closet
	return entry_point

/// Accessor for the exit_point var.
/datum/event/bluespace_locker/proc/exit_point() as /obj/structure/closet
	return exit_point

