/obj/machinery/computer/area_atmos

	name = "Area Air Control"
	desc = "A computer used to control the stationary scrubbers and pumps in the area."
	icon_keyboard = "atmos_key"
	icon_screen = "area_atmos"

	/// Scrubbers found by the last scan (a relation view: dead ones leave by themselves).
	var/list/obj/machinery/portable_atmospherics/powered/scrubber/huge/connectedscrubbers
	var/status = "" as text

	var/range = 25 as num

	//Simple variable to prevent me from doing attack_hand in both this and the child computer
	var/zone = "This computer is working on a wireless range, the range is currently limited to " as text

CAPABILITIES(/obj/machinery/computer/area_atmos)
	setup(PROC_REF(scanscrubbers))
	configure(light_glow(color = "#e6ffff"))
	op("allon", ui_act("allon"), then(PROC_REF(ui_act_allon)))
	op("alloff", ui_act("alloff"), then(PROC_REF(ui_act_alloff)))
	op("scan", ui_act("scan"), then(PROC_REF(ui_act_scan)))
	ref_many(nameof(connectedscrubbers))
	interface("AreaScrubberControl")
	ui_shape(scrubbers = list_of(row(id = schema_text(), name = schema_text(), on = bool(), pressure = num(), flow_rate = num(), load = num(), area = schema_text())))
	op("toggle", ui_act("toggle", arg("id", schema_text(4096))), then(PROC_REF(ui_act_toggle)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/area_atmos)))

/// The connected scrubber with this id, or null.
/obj/machinery/computer/area_atmos/proc/scrubber_by_id(scrub_id as text) as /obj/machinery/portable_atmospherics/powered/scrubber/huge
	for(var/obj/machinery/portable_atmospherics/powered/scrubber/huge/S as anything in connectedscrubbers)
		if("[S.id]" == "[scrub_id]")
			return S
	return null

/obj/machinery/computer/area_atmos/ui_data(datum/act/eval/A)
	var/list/working /*: list(list(text = null|num|text)) */ = list()
	for(var/obj/machinery/portable_atmospherics/powered/scrubber/huge/scrubber as anything in connectedscrubbers)
		if(!validscrubber(scrubber))
			rel_remove(src, nameof(connectedscrubbers), scrubber)
			continue
		working.Add(list(list(
			"id" = "[scrubber.id]",
			"name" = scrubber.name,
			"on" = scrubber.on,
			"pressure" = scrubber.air_contents.return_pressure(),
			"flow_rate" = scrubber.last_flow_rate,
			"load" = scrubber.last_power_draw,
			"area" = get_area(scrubber)?.name,
		)))

	return list("scrubbers" = working)

/obj/machinery/computer/area_atmos/proc/ui_act_toggle(datum/act/op/A, id as text) as num
	var/scrub_id = id
	var/obj/machinery/portable_atmospherics/powered/scrubber/huge/S = scrubber_by_id(scrub_id)
	if(!validscrubber(S))
		rel_remove(src, nameof(/obj/machinery/computer/area_atmos::connectedscrubbers), S)
		return OP_OK
	S.set_on(!S.on)
	return OP_OK

/obj/machinery/computer/area_atmos/proc/ui_act_allon(datum/act/op/A) as num
	toggle_all(TRUE)
	return OP_OK

/obj/machinery/computer/area_atmos/proc/ui_act_alloff(datum/act/op/A) as num
	toggle_all(FALSE)
	return OP_OK

/obj/machinery/computer/area_atmos/proc/ui_act_scan(datum/act/op/A) as num
	scanscrubbers_user(A.actor)
	return OP_OK

/obj/machinery/computer/area_atmos/proc/toggle_all(on as num) as null
	for(var/obj/machinery/portable_atmospherics/powered/scrubber/huge/S as anything in connectedscrubbers)
		if(!validscrubber(S))
			rel_remove(src, nameof(connectedscrubbers), S)
			continue
		S.set_on(on)

/obj/machinery/computer/area_atmos/proc/validscrubber(obj/machinery/portable_atmospherics/powered/scrubber/huge/scrubber as obj) as num
	if(!isobj(scrubber) || get_dist(scrubber.loc, src.loc) > src.range || scrubber.loc.z != src.loc.z)
		return FALSE
	return TRUE

/obj/machinery/computer/area_atmos/proc/scanscrubbers() as num
	rel_clear(src, nameof(connectedscrubbers))

	var/found = 0
	for(var/obj/machinery/portable_atmospherics/powered/scrubber/huge/scrubber in exterior_range(range, src.loc))
		found = 1
		rel_add(src, nameof(connectedscrubbers), scrubber)

	if(!found)
		status = "ERROR: No scrubber found!"

/obj/machinery/computer/area_atmos/proc/scanscrubbers_user(mob/user) as null //Used when the user is in the UI and scans for scrubbers.
	scanscrubbers()

// The one that only works in the same map area
/obj/machinery/computer/area_atmos/area
	zone = "This computer is working in a wired network limited to this area."

/obj/machinery/computer/area_atmos/area/scanscrubbers(mob/user)
	rel_clear(src, nameof(connectedscrubbers))

	var/found = 0
	var/area/A = get_area(src)
	for(var/obj/machinery/portable_atmospherics/powered/scrubber/huge/scrubber in area_contents_of_type(A, /obj/machinery/portable_atmospherics/powered/scrubber/huge))
		rel_add(src, nameof(connectedscrubbers), scrubber)
		found = 1

	if(!found)
		status = "ERROR: No scrubber found!"

/obj/machinery/computer/area_atmos/area/scanscrubbers_user(mob/user) //Used when the user is in the UI and scans for scrubbers.
	scanscrubbers()

/obj/machinery/computer/area_atmos/area/validscrubber(obj/machinery/portable_atmospherics/powered/scrubber/huge/scrubber)
	if(!istype(scrubber))
		return FALSE

	if(get_area(scrubber) == get_area(src))
		return TRUE

	return FALSE


// The one that only works in the same map area
/obj/machinery/portable_atmospherics/powered/scrubber/huge/var/scrub_id = "generic" as text

/obj/machinery/computer/area_atmos/tag
	name = "Heavy Scrubber Control"
	zone = "This computer is operating industrial scrubbers nearby."
	var/scrub_id = "generic" as text
	var/last_scan = 0 as num

/obj/machinery/computer/area_atmos/tag/scanscrubbers()
	if(last_scan && ELAPSED(src, last_scan, CLOCK_WORLD) < 20 SECONDS)
		return 0
	else
		STAMP(src, last_scan, CLOCK_WORLD)

	rel_clear(src, nameof(connectedscrubbers))

	for(var/obj/machinery/portable_atmospherics/powered/scrubber/huge/scrubber in world)
		if(scrubber.scrub_id == src.scrub_id)
			rel_add(src, nameof(connectedscrubbers), scrubber)

	SStgui.update_uis(src)

/obj/machinery/computer/area_atmos/tag/validscrubber(obj/machinery/portable_atmospherics/powered/scrubber/huge/scrubber)
	if(!istype(scrubber))
		return FALSE

	if(scrubber.scrub_id == src.scrub_id)
		return TRUE

	return FALSE
