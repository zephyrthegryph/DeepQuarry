/datum/event/prison_break
	startWhen		= 5
	announceWhen	= 75

	var/releaseWhen = 60 as num
	var/list/area/areas		//List of areas to affect. Filled by start()

	var/eventDept = "Security" as text			//Department name in announcement
	var/list/areaNotType /* Area types to specifically exclude. */ //: list(path)

//Area types to include.
TYPE_TABLE_DECLARE(/datum/event/prison_break, prison_break_area_types, list(/area/security/prison, /area/security/brig))

//Names of areas mentioned in AI and Engineering announcements
TYPE_TABLE_DECLARE(/datum/event/prison_break, prison_break_area_names, list("Brig"))

/datum/event/prison_break/virology
	eventDept = "Medical"

TYPE_TABLE(/datum/event/prison_break/virology, prison_break_area_types, list(/area/medical/virology, /area/medical/virologyaccess))

TYPE_TABLE(/datum/event/prison_break/virology, prison_break_area_names, list("Virology"))

/datum/event/prison_break/xenobiology
	eventDept = "Science"
	areaNotType = list(/area/rnd/xenobiology/xenoflora, /area/rnd/xenobiology/xenoflora_storage)

TYPE_TABLE(/datum/event/prison_break/xenobiology, prison_break_area_types, list(/area/rnd/xenobiology))

TYPE_TABLE(/datum/event/prison_break/xenobiology, prison_break_area_names, list("Xenobiology"))

/datum/event/prison_break/station
	eventDept = "Station"
	areaNotType = list(/area/rnd/xenobiology/xenoflora, /area/rnd/xenobiology/xenoflora_storage)

TYPE_TABLE(/datum/event/prison_break/station, prison_break_area_types, list(/area/security/prison, /area/security/brig, /area/medical/virology, /area/medical/virologyaccess, /area/rnd/xenobiology))

TYPE_TABLE(/datum/event/prison_break/station, prison_break_area_names, list("Brig","Virology","Xenobiology"))


/datum/event/prison_break/setup()
	set_announceWhen(rand(75, 105))
	releaseWhen = rand(60, 90)

	src.set_endWhen(src.releaseWhen+2)


/datum/event/prison_break/announce()
	if(areas && length(areas) > 0)
		GLOB.command_announcement.Announce("[pick("Gr3y.T1d3 virus","Malignant trojan")] detected in [station_name()] [(eventDept == "Security")? "imprisonment":"containment"] subroutines. Secure any compromised areas immediately. Involvement of [using_map.facility_type] AI is recommended.", "[eventDept] Alert", ANNOUNCER_MSG_GREYTIDEVIRUS)


/datum/event/prison_break/start()
	for(var/area/A in world)
		if(is_type_in_list(A,TYPE_TABLE_GET(src, prison_break_area_types)) && !is_type_in_list(A,areaNotType))
			LAZYADD(areas, A)

	if(areas && length(areas) > 0)
		var/my_department = "[station_name()] firewall subroutines"
		var/rc_message = "An unknown malicious program has been detected in the [english_list(TYPE_TABLE_GET(src, prison_break_area_names))] lighting and airlock control systems at [stationtime2text()]. Systems will be fully compromised within approximately three minutes. Direct intervention is required immediately.<br>"
		for(var/obj/machinery/message_server/MS in REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS))
			MS.send_rc_message("Engineering", my_department, rc_message, "", "", 2)
		for(var/mob/living/silicon/ai/A in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			to_chat(A, span_danger("Malicious program detected in the [english_list(TYPE_TABLE_GET(src, prison_break_area_names))] lighting and airlock control systems by [my_department]."), type = MESSAGE_TYPE_WARNING)

	else
		log_world("ERROR: Could not initate grey-tide. Unable to find suitable containment area.")
		kill()


/datum/event/prison_break/tick()
	if(activeFor == releaseWhen)
		if(areas && length(areas) > 0)
			var/obj/machinery/power/apc/theAPC = null
			for(var/area/A in areas)
				theAPC = A.get_apc()
				if(theAPC && theAPC.operating)	//If the apc's off, it's a little hard to overload the lights.
					for(var/obj/machinery/light/L in contents_of(A))
						L.flicker(10)


/datum/event/prison_break/end()
	for(var/area/A in shuffle(areas))
		A.prison_break()

