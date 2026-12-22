/obj/item/communicator/proc/analyze_air() as /list /*returns: list(list(text = num|text))*/
	var/turf/location = get_turf(src)
	return get_gas_mixture_default_scan_data(location?.return_air())

// Proc - compile_news()
// Parameters - user: the newsfeed viewer receiving attached images
// Description - Returns the list of newsfeeds, compiled for template processing
/obj/item/communicator/proc/compile_news(mob/user) as /list /*returns: list(list(text = list(list(text = num|text))|num|text))*/
	var/list/feeds /*: list(list(text = list(list(text = num|text))|num|text)) */ = list()
	for(var/datum/feed_channel/channel in GLOB.news_network.network_channels)
		var/list/messages /*: list(list(text = num|text)) */ = list()
		if(!channel.censored && channel.channel_name != "Vir News Network") //Do not load the 'IC news' channel as it is simply too long.
			var/index = 0
			for(var/datum/feed_message/FM in channel.messages)
				index++
				if(FM.img)
					user << browse_rsc(FM.img, "pda_news_tmp_photo_[feeds["channel"]]_[index].png")
				// News stories are HTML-stripped but require newline replacement to be properly displayed in NanoUI
				var/body = replacetext(FM.body, "\n", "<br>")
				messages[++messages.len] = list(
						"author" = FM.author,
						"body" = body,
						"message_type" = FM.message_type,
						"time_stamp" = FM.time_stamp,
						"has_image" = (FM.img != null),
						"caption" = FM.caption,
						"index" = index
					)

		feeds[++feeds.len] = list(
					"name" = channel.channel_name,
					"censored" = channel.censored,
					"author" = channel.author,
					"messages" = messages,
					"index" = feeds.len + 1 // actually align them, since I guess the population of the list doesn't occur until after the evaluation of the new entry's contents
					)
	return feeds

// Proc - get_recent_news()
// Parameters - none
// Description - Returns the latest three newscasts, compiled for template processing
/obj/item/communicator/proc/get_recent_news() as /list /*returns: list(list(text = num|text))*/
	var/list/news /*: list(list(text = num|text)) */ = list()

	// Compile all the newscasts
	var/channel_index = 0
	for(var/datum/feed_channel/channel in GLOB.news_network.network_channels)
		channel_index++ // the same position compile_news() gives the channel in the feeds list
		if(!channel.censored)
			for(var/datum/feed_message/FM in channel.messages)
				var/body = replacetext(FM.body, "\n", "<br>")
				news[++news.len] = list(
							"index" = channel_index,
							"channel" = channel.channel_name,
							"author" = FM.author,
							"body" = body,
							"message_type" = FM.message_type,
							"time_stamp" = FM.time_stamp,
							"has_image" = (FM.img != null),
							"caption" = FM.caption,
							"time" = FM.post_time
							)

	// Cut out all but the youngest three
	if(news.len > 3)
		sortByKey(news, "time")
		news.Cut(1, news.len - 2) // Last three have largest timestamps, youngest posts
		news.Swap(1, 3) // List is sorted in ascending order of timestamp, we want descending

	return news



// Putting the commcard data harvesting helpers here
// Not ideal to put all the procs on the base type
// but it may open options for adminbus,
// And it saves duplicated code


// Medical records
/obj/item/commcard/proc/get_med_records() as /list /*returns: list(record(name = text, record = list(record(tab = text, val = text|num|null))))*/
	var/med_records[0]
	for(var/datum/data/record/M in sortRecord(GLOB.data_core.medical))
		var/record[0]
		record[++record.len] = list("tab" = "Name", "val" = M.fields["name"])
		record[++record.len] = list("tab" = "ID", "val" = M.fields["id"])
		record[++record.len] = list("tab" = "Blood Type", "val" = M.fields["b_type"])
		record[++record.len] = list("tab" = "DNA #", "val" = M.fields["b_dna"])
		record[++record.len] = list("tab" = "Gender", "val" = M.fields["id_gender"])
		record[++record.len] = list("tab" = "Entity Classification", "val" = M.fields["brain_type"])
		record[++record.len] = list("tab" = "Minor Disorders", "val" = M.fields["mi_dis"])
		record[++record.len] = list("tab" = "Major Disorders", "val" = M.fields["ma_dis"])
		record[++record.len] = list("tab" = "Allergies", "val" = M.fields["alg"])
		record[++record.len] = list("tab" = "Condition", "val" = M.fields["cdi"])
		record[++record.len] = list("tab" = "Notes", "val" = M.fields["notes"])

		med_records[++med_records.len] = list("name" = M.fields["name"], "record" = record)
	return med_records


// Employment records
/obj/item/commcard/proc/get_emp_records() as /list /*returns: list(record(name = text, record = list(record(tab = text, val = text|num|null))))*/
	var/emp_records[0]
	for(var/datum/data/record/G in sortRecord(GLOB.data_core.general))
		var/record[0]
		record[++record.len] = list("tab" = "Name", "val" = G.fields["name"])
		record[++record.len] = list("tab" = "ID", "val" = G.fields["id"])
		record[++record.len] = list("tab" = "Rank", "val" = G.fields["rank"])
		record[++record.len] = list("tab" = "Fingerprint", "val" = G.fields["fingerprint"])
		record[++record.len] = list("tab" = "Entity Classification", "val" = G.fields["brain_type"])
		record[++record.len] = list("tab" = "Sex", "val" = G.fields["sex"])
		record[++record.len] = list("tab" = "Species", "val" = G.fields["species"])
		record[++record.len] = list("tab" = "Age", "val" = G.fields["age"])
		record[++record.len] = list("tab" = "Notes", "val" = G.fields["notes"])

		emp_records[++emp_records.len] = list("name" = G.fields["name"], "record" = record)
	return emp_records


// Security records
/obj/item/commcard/proc/get_sec_records() as /list /*returns: list(record(name = text, record = list(record(tab = text, val = text|num|null))))*/
	var/sec_records[0]
	for(var/datum/data/record/G in sortRecord(GLOB.data_core.general))
		var/record[0]
		record[++record.len] = list("tab" = "Name", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Sex", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Species", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Age", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Rank", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Fingerprint", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Physical Status", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Mental Status", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Criminal Status", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Major Crimes", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Minor Crimes", "val" = G.fields[""])
		record[++record.len] = list("tab" = "Notes", "val" = G.fields["notes"])

		sec_records[++sec_records.len] = list("name" = G.fields["name"], "record" = record)
	return sec_records


// Status of all secbots
// Weaker than what PDAs appear to do, but as of 7/1/2018 PDA secbot access is nonfunctional
/obj/item/commcard/proc/get_sec_bot_access() as /list /*returns: list(record(bot = text, status = list(record(tab = text, val = text|null))))*/
	var/sec_bots[0]
	for(var/mob/living/bot/secbot/S in REGISTRY_MEMBERS(REGISTRY_MOBS))
		// Get new bot
		var/status[0]
		status[++status.len] = list("tab" = "Name", "val" = sanitize(S.name))

		// If it's turned off, then it shouldn't be broadcasting any further info
		if(!S.on)
			status[++status.len] = list("tab" = "Power", "val" = span_red("Off")) // Encoding the span classes here so I don't have to do complicated switches in the ui template
			continue
		status[++status.len] = list("tab" = "Power", "val" = span_green("On"))

		// -- What it's doing
		// If it's engaged, then say who it thinks it's engaging
		if(S.target)
			status[++status.len] = list("tab" = "Status", "val" = span_red("Apprehending Target"))
			status[++status.len] = list("tab" = "Target", "val" = S.target_name(S.target))
		// Else if it's patrolling
		else if(S.will_patrol)
			status[++status.len] = list("tab" = "Status", "val" = span_green("Patrolling"))
		// Otherwise we don't know what it's doing
		else
			status[++status.len] = list("tab" = "Status", "val" = span_yellow("Idle"))

		// Where it is
		status[++status.len] = list("tab" = "Location", "val" = sanitize("[get_area(S.loc)]"))

		// Append bot to the list
		sec_bots[++sec_bots.len] = list("bot" = S.name, "status" = status)
	return sec_bots


// Code and frequency of stored signalers
// Supports multiple signalers within the device
/obj/item/commcard/proc/get_int_signalers() as /list /*returns: list(record(ref = num, status = list(record(tab = text, val = num))))*/
	var/signalers[0]
	for(var/obj/item/assembly/signaler/S in internal_devices)
		var/unit[0]
		unit[++unit.len] = list("tab" = "Code", "val" = S.code)
		unit[++unit.len] = list("tab" = "Frequency", "val" = S.frequency)

		signalers[++signalers.len] = list("ref" = handle_of(S), "status" = unit)

	return signalers

// Returns list of all powernet sensors currently visible to the commcard
/obj/item/commcard/proc/find_powernet_sensors() as /list /*returns: list(/obj/machinery/power/sensor)*/
	var/grid_sensors[0]

	// Find all the powernet sensors we need to pull data from
	// Copied from /datum/nano_module/power_monitor/proc/refresh_sensors(),
	// located in '/code/modules/nano/modules/power_monitor.dm'
	// Minor tweaks for efficiency and cleanliness
	var/turf/T = get_turf(src)
	if(T)
		var/list/levels = using_map.get_map_levels(T.z, FALSE)
		for(var/obj/machinery/power/sensor/S in REGISTRY_MEMBERS(REGISTRY_MACHINES))
			if((S.long_range) || (S.loc.z in levels) || (S.loc.z == T.z)) // Consoles have range on their Z-Level. Sensors with long_range var will work between Z levels.
				if(S.name_tag == "#UNKN#") // Default name. Shouldn't happen!
					warning("Powernet sensor with unset ID Tag! [S.x]X [S.y]Y [S.z]Z")
				else
					grid_sensors += S
	return grid_sensors

// List of powernets
/obj/item/commcard/proc/get_powernet_monitoring_list() as /list /*returns: list(record(name = text, alarm = num))*/
	// Fetch power monitor data
	var/sensors[0]

	for(var/obj/machinery/power/sensor/S in internal_data["grid_sensors"])
		var/list/focus = S.return_reading_data()

		sensors[++sensors.len] = list(
				"name" = S.name_tag,
				"alarm" = focus["alarm"]
			)

	return sensors

// Information about the targeted powernet
/obj/item/commcard/proc/get_powernet_target(target_sensor) as /list /*returns: list(text = list(list(text = list(list(text = null|num|text))|null|num|text)|list(text = text))|list(list(text = null|num|text))|null|num|text)*/
	if(!target_sensor)
		return

	var/powernet_target[0]

	for(var/obj/machinery/power/sensor/S in internal_data["grid_sensors"])
		var/list/focus = S.return_reading_data()

		// Packages the span class here so it doesn't need to be interpreted w/in the for loop in the ui template
		var/load_stat = span_green("Optimal")
		if(focus["load_percentage"] >= 95)
			load_stat = span_red("DANGER: Overload")
		else if(focus["load_percentage"] >= 85)
			load_stat = span_yellow("WARNING: High Load")

		var/alarm_stat = focus["alarm"] ? span_red("WARNING: Abnormal activity detected!") : span_green("Secure")

		if(target_sensor == S.name_tag)
			powernet_target = list(
				"name" = S.name_tag,
				"alarm" = focus["alarm"],
				"error" = focus["error"],
				"apc_data" = focus["apc_data"],
				"status" = list(
						list("field" = "Network Load Status", "statval" = load_stat),
						list("field" = "Network Security Status", "statval" = alarm_stat),
						list("field" = "Load Percentage", "statval" = focus["load_percentage"]),
						list("field" = "Available Power", "statval" = focus["total_avail"]),
						list("field" = "APC Power Usage", "statval" = focus["total_used_apc"]),
						list("field" = "Other Power Usage", "statval" = focus["total_used_other"]),
						list("field" = "Total Usage", "statval" = focus["total_used_all"])
					)
			)

	return powernet_target

// Compiles the locations of all janitorial paraphernalia, as used by janitorialLocator.tmpl
/obj/item/commcard/proc/get_janitorial_locations() as /list /*returns: list(record(field = text, val = text))*/
	// Fetch janitorial locator
	var/janidata[0]
	var/list/cleaningList = list()
	cleaningList += REGISTRY_MEMBERS(REGISTRY_MOPS) + REGISTRY_MEMBERS(REGISTRY_MOP_BUCKETS) + REGISTRY_MEMBERS(REGISTRY_JANITORIAL_CARTS)

	// User's location: the place as the GPS reads it (gps_place(): on the exterior route the canonical cell on its deck's level, else x, y, z).
	var/turf/userloc = get_turf(src)
	var/list/here /*: tuple(text, text, num) */
	if(isturf(userloc))
		here = gps_place(userloc)
		janidata[++janidata.len] = list("field" = "Current Location", "val" = span_green(janitorial_place_text(here)))
	else
		janidata[++janidata.len] = list("field" = "Current Location", "val" = span_red("Unknown"))
		return janidata // If the user isn't on a valid turf, then it shouldn't be able to find anything anyways

	var/across = 0
	// Mops, mop buckets, janitorial carts.
	for(var/obj/C in cleaningList)
		var/turf/T = get_turf(C)
		if(isturf(T) )//&& T.z in using_map.get_map_levels(userloc, FALSE))
			var/list/there /*: tuple(text, text, num) */ = gps_place(T)
			if(there[3] == here[3])
				if(T.z != userloc.z)
					across++
				janidata[++janidata.len] = list("field" = apply_text_macros("\proper [C.name]"), "val" = span_green(janitorial_place_text(there)))
			else
				janidata[++janidata.len] = list("field" = apply_text_macros("\proper [C.name]"), "val" = span_yellow(janitorial_place_text(there)))

	// Cleanbots
	for(var/mob/living/bot/cleanbot/B in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
		var/turf/T = get_turf(B)
		if(isturf(T) )//&& T.z in using_map.get_map_levels(userloc, FALSE))
			var/textout = ""
			if(B.on)
				textout += "Status: <span class='good'>Online</span><br>"
				var/list/there /*: tuple(text, text, num) */ = gps_place(T)
				if(there[3] == here[3])
					if(T.z != userloc.z)
						across++
					textout += span_green(janitorial_place_text(there))
				else
					textout += span_yellow(janitorial_place_text(there))
			else
				textout += "Status: <span class='bad'>Offline</span>"

			janidata[++janidata.len] = list("field" = "[B.name]", "val" = textout)

	if(across)
		log_mapping("exterior: custodial locator at z[userloc.z] [userloc.x],[userloc.y] (place [here[1]],[here[2]] on z[here[3]]) lists [across] item(s) on its level across a seam, by their canonical places")

	return janidata

/// "x, y, level name" of a place (gps_place()), as the custodial locator lists it.
/obj/item/commcard/proc/janitorial_place_text(list/at /*: tuple(text, text, num) */) as text
	return "[at[1]], [at[2]], [using_map.get_zlevel_name(at[3])]"

// Compiles the three lists used by GPS_access.tmpl
// The contents of the three lists are inherently related, so separating them into different procs would be largely redundant
/obj/item/commcard/proc/get_GPS_lists() as /list /*returns: tuple(list(list(text = num|text)), list(list(text = /obj/item/gps|null|num|text)), list(text = null|num|text))*/
	// GPS Access
	var/list/intgps = list() // Gps devices within the commcard -- Allow tag edits, turning on/off, etc
	var/list/extgps = list() // Gps devices not inside the commcard -- Print locations if a gps is on
	var/list/stagps /*: list(text = null|num|text) */ = list() // Gps net status, location, whether it's on, if it's got long range
	var/obj/item/gps/cumulative = new(src)
	cumulative.set_tracking(FALSE)
	cumulative.set_local_mode(TRUE) // Won't detect long-range signals automatically
	cumulative.set_long_range(FALSE)
	var/list/toggled_gps /*: list(/obj/item/gps) */ = list() // List of GPS units that are turned off before display_list() is called

	for(var/obj/item/gps/G in internal_devices)
		var/gpsdata[0]
		if(G.tracking && !emp_disabled(G))
			cumulative.set_tracking(TRUE) // Turn it on
			if(G.long_range)
				cumulative.set_long_range(TRUE) // It can detect long-range
				if(!G.local_mode)
					cumulative.set_local_mode(FALSE) // It is detecting long-range

		gpsdata["ref"] = handle_of(G)
		gpsdata["tag"] = G.gps_tag
		gpsdata["power"] = G.tracking
		gpsdata["local_mode"] = G.local_mode
		gpsdata["long_range"] = G.long_range
		gpsdata["hide_signal"] = G.hide_signal
		gpsdata["can_hide"] = G.can_hide_signal

		intgps[++intgps.len] = gpsdata // Add it to the list

		if(G.tracking)
			G.set_tracking(FALSE) // Disable the internal gps units so they don't show up in the report
			toggled_gps += G

	for(var/obj/item/gps/G in toggled_gps) // Reenable any internal GPS units
		G.set_tracking(TRUE)

	stagps["enabled"] = cumulative.tracking
	stagps["long_range_en"] = (cumulative.long_range && !cumulative.local_mode)

	var/turf/curr = get_turf(cumulative)
	var/area/my_area = get_area(cumulative)
	// The place as the GPS reads it (gps_place(): on the exterior route the canonical cell on its deck's level). The numeric fields are numbers
	// wherever the place is one (always off the route, and on the route's own frame); on a far page's frame ("page:cell" text) they are null
	// (gps_place_number()).
	var/list/here /*: tuple(text, text, num) */ = gps_place(curr)
	stagps["my_area_name"] = strip_improper(my_area.name)
	stagps["curr_x"] = gps_place_number(here[1])
	stagps["curr_y"] = gps_place_number(here[2])
	stagps["curr_z"] = here[3]
	stagps["curr_z_name"] = strip_improper(using_map.get_zlevel_name(here[3]))

	var/list/gps_list = list()
	var/across = 0
	var/z_level_det = using_map.get_map_levels(here[3], cumulative.long_range)
	for(var/obj/item/gps/G in REGISTRY_MEMBERS(REGISTRY_GPS) - cumulative)

		if(!cumulative.can_track(G, z_level_det))
			continue

		var/list/gps_data /*: list(text = /obj/item/gps|null|num|text) */ = list()
		gps_data["ref"] = G
		gps_data["gps_tag"] = G.gps_tag

		var/area/A = get_area(G)
		gps_data["area_name"] = strip_improper(A.get_name())

		var/turf/T = get_turf(G)
		var/list/there /*: tuple(text, text, num) */ = gps_place(T)
		// Bearing and offset through the route's seams on one level (gps_offset(), exterior_angle()); raw on one z, as before.
		var/list/offset /*: list(num) */ = gps_offset(curr, T)
		var/degrees = exterior_angle(curr, T)
		gps_data["z_name"] = strip_improper(using_map.get_zlevel_name(there[3]))
		gps_data["direction"] = get_adir(curr, T, degrees)
		gps_data["degrees"] = round(degrees)
		gps_data["distX"] = offset ? offset[1] : T.x - curr.x
		gps_data["distY"] = offset ? offset[2] : T.y - curr.y
		gps_data["distance"] = exterior_dist(curr, T)
		gps_data["local"] = (here[3] == there[3])
		gps_data["x"] = gps_place_number(there[1])
		gps_data["y"] = gps_place_number(there[2])
		if(offset && T.z != curr.z)
			across++

		UNTYPED_LIST_ADD(gps_list, gps_data)

	if(across)
		log_mapping("exterior: communicator GPS at z[curr.z] [curr.x],[curr.y] (place [here[1]],[here[2]] on z[here[3]]) lists [across] unit(s) across a seam, measured canonically")

	extgps = gps_list // Compiled by the GPS

	spent(cumulative) // Don't want spare GPS units building up in the contents

	return list(
			intgps,
			extgps,
			stagps
		)

// Collects the current status of the supply shuttle
// Copied from /obj/machinery/computer/supplycomp/ui_interact(),
// code\game\machinery\computer\supply.dm, starting at line 55
/obj/item/commcard/proc/get_supply_shuttle_status() as /list /*returns: list(text = null|num|text)*/
	var/list/shuttle_status /*: list(text = null|num|text) */ = list()
	var/datum/shuttle/autodock/ferry/supply/shuttle = SSsupply.cargo_shuttle()

	if(shuttle)
		if(shuttle.has_arrive_time())
			shuttle_status["location"] = "In transit"
			shuttle_status["mode"] = SUP_SHUTTLE_TRANSIT
			shuttle_status["time"] = shuttle.eta_minutes()

		else
			shuttle_status["time"] = 0
			if(shuttle.at_station())
				if(shuttle.shuttle_docking_controller)
					switch(shuttle.shuttle_docking_controller.get_docking_status())
						if("docked")
							shuttle_status["location"] = "Docked"
							shuttle_status["mode"] = SUP_SHUTTLE_DOCKED
						if("undocked")
							shuttle_status["location"] = "Undocked"
							shuttle_status["mode"] = SUP_SHUTTLE_UNDOCKED
						if("docking")
							shuttle_status["location"] = "Docking"
							shuttle_status["mode"] = SUP_SHUTTLE_DOCKING
							shuttle_status["force"] = shuttle.can_force()
						if("undocking")
							shuttle_status["location"] = "Undocking"
							shuttle_status["mode"] = SUP_SHUTTLE_UNDOCKING
							shuttle_status["force"] = shuttle.can_force()

				else
					shuttle_status["location"] = "Station"
					shuttle_status["mode"] = SUP_SHUTTLE_DOCKED

			else
				shuttle_status["location"] = "Away"
				shuttle_status["mode"] = SUP_SHUTTLE_AWAY

			if(shuttle.can_launch())
				shuttle_status["launch"] = 1
			else if(shuttle.can_cancel())
				shuttle_status["launch"] = 2
			else
				shuttle_status["launch"] = 0

		switch(shuttle.moving_status)
			if(SHUTTLE_IDLE)
				shuttle_status["engine"] = "Idle"
			if(SHUTTLE_WARMUP)
				shuttle_status["engine"] = "Warming up"
			if(SHUTTLE_INTRANSIT)
				shuttle_status["engine"] = "Engaged"

	else
		shuttle_status["mode"] = SUP_SHUTTLE_ERROR

	return shuttle_status

// Compiles the list of supply orders
// Copied from /obj/machinery/computer/supplycomp/ui_interact(),
// code\game\machinery\computer\supply.dm, starting at line 130
/obj/item/commcard/proc/get_supply_orders() as /list /*returns: list(list(text = json))*/
	var/orders[0]
	for(var/datum/supply_order/S in supply_order_history())
		orders[++orders.len] = list(
				"ref" = handle_of(S),
				"status" = S.status,
				"entries" = list(
						list("field" = "Supply Pack", "entry" = S.name),
						list("field" = "Cost", "entry" = S.cost),
						list("field" = "Index", "entry" = S.index),
						list("field" = "Reason", "entry" = S.comment),
						list("field" = "Ordered by", "entry" = S.ordered_by),
						list("field" = "Ordered at", "entry" = S.ordered_at),
						list("field" = "Approved by", "entry" = S.approved_by),
						list("field" = "Approved at", "entry" = S.approved_at)
					)
			)

	return orders

// Compiles the list of supply export receipts
// Copied from /obj/machinery/computer/supplycomp/ui_interact(),
// code\game\machinery\computer\supply.dm, starting at line 147
/obj/item/commcard/proc/get_supply_receipts() as /list /*returns: list(list(text = json))*/
	var/receipts[0]
	for(var/datum/exported_crate/E in supply_exported_crates())
		receipts[++receipts.len] = list(
				"ref" = handle_of(E),
				"contents" = E.rows,
				"error" = E.rows?["error"], // a receipt with no lines has no rows list
				"title" = list(
						list("field" = "Name", "entry" = E.name),
						list("field" = "Value", "entry" = E.value)
					)
			)
	return receipts


// Compiles the list of supply packs for the category currently stored in internal_data["supply_category"]
// Copied from /obj/machinery/computer/supplycomp/ui_interact(),
// code\game\machinery\computer\supply.dm, starting at line 147
/obj/item/commcard/proc/get_supply_pack_list() as /list /*returns: list(list(text = json))*/
	var/supply_packs[0]
	for(var/pack_name in supply_supply_pack())
		var/datum/supply_pack/P = supply_supply_pack()[pack_name]
		if(P.group == internal_data["supply_category"])
			var/list/pack = list(
					"name" = P.name,
					"cost" = P.cost,
					"contraband" = P.contraband,
					"manifest" = uniqueList(P.manifest),
					"random" = P.num_contained,
					"expand" = 0,
					"ref" = handle_of(P)
				)

			if(P in internal_data["supply_pack_expanded"])
				pack["expand"] = 1

			supply_packs[++supply_packs.len] = pack

	return supply_packs


// Compiles miscellaneous data and permissions used by the supply template
/obj/item/commcard/proc/get_misc_supply_data() as /list /*returns: list(text = json)*/
	return list(
			"shuttle_auth" = (internal_data["supply_controls"] & SUP_SEND_SHUTTLE),
			"order_auth" = (internal_data["supply_controls"] & SUP_ACCEPT_ORDERS),
			"supply_points" = SSsupply.budget_balance(),
			"supply_categories" = GLOB.all_supply_groups
		)

/obj/item/commcard/proc/get_status_display() as /list /*returns: list(text = null|num|text)*/
	return list(
			"line1" = internal_data["stat_display_line1"],
			"line2" = internal_data["stat_display_line2"],
			"active_line1" = internal_data["stat_display_active1"],
			"active_line2" = internal_data["stat_display_active2"],
			"active" = internal_data["stat_display_special"]
		)

/obj/item/commcard/proc/find_blast_doors() as /list /*returns: list(/obj/machinery/door/blast)*/
	var/target_doors[0]
	for(var/obj/machinery/door/blast/B in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(B.id == internal_data["shuttle_door_code"])
			target_doors += B

	return target_doors
