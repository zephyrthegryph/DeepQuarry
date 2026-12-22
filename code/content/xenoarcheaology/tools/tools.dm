/obj/item/measuring_tape
	name = "measuring tape"
	desc = "A coiled metallic tape used to check dimensions and lengths."
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "measuring"
	MATERIAL_BULK(MAT_STEEL, 100)
	w_class = ITEMSIZE_SMALL

/obj/item/storage/bag/fossils
	name = "Fossil Satchel"
	desc = "Transports delicate fossils in suspension so they don't break during transit."
	icon = 'icons/obj/mining.dmi'
	icon_state = "satchel"
	w_class = ITEMSIZE_NORMAL
	grid_w = 12
	grid_h = 10


CAPABILITIES(/obj/item/storage/bag/fossils)
	configure(item_worn(slots = SLOT_BELT | SLOT_POCKET))
	configure(storage(accepts = list(/obj/item/fossil), max_size = ITEMSIZE_NORMAL))

/obj/item/storage/box/samplebags
	name = "sample bag box"
	desc = "A box claiming to contain sample bags."

CAPABILITIES(/obj/item/storage/box/samplebags)
	initial_contents(/obj/item/evidencebag/sample, count = 7)

/// The bags a sample bag box holds: evidence bags labelled for research samples.
/obj/item/evidencebag/sample
	name = "sample bag"
	desc = "a bag for holding research samples."

MATERIAL_MIX(/obj/item/ano_scanner, list(MAT_STEEL = 10000,MAT_GLASS = 5000))
/obj/item/ano_scanner
	name = "Alden-Saraspova counter"
	desc = "Aids in triangulation of exotic particles."
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "xenoarch_scanner"
	item_state = "analyzer"
	w_class = ITEMSIZE_SMALL

	var/last_scan_time = 0 as num
	var/scan_delay = 25 as num
	var/last_repopulation_time = 0 as num
	var/repopulation_delay = 600 as num //Anti spam.

CAPABILITIES(/obj/item/ano_scanner)
	configure(item_worn(slots = SLOT_BELT))
	op("scan_anomalies", in_hand(), then(PROC_REF(scan_requested)))

/obj/item/ano_scanner/proc/scan_requested(datum/act/op/A) as num
	interact(A.actor)
	return OP_OK

/obj/item/ano_scanner/interact(mob/user)
	if(ELAPSED(src, last_scan_time, CLOCK_WORLD) >= scan_delay)
		STAMP(src, last_scan_time, CLOCK_WORLD)

		var/nearestTargetDist = -1
		var/nearestTargetId

		var/nearestSimpleTargetDist = -1
		var/turf/cur_turf = get_turf(src)

		if(SSxenoarch) //Sanity check due to runtimes ~Z
			for(var/turf/simulated/mineral/T as anything in SSxenoarch.artifact_spawning_turfs)
				if(T.density && T.artifact_find)
					if(T.z == cur_turf.z)
						var/cur_dist = get_dist(cur_turf, T) * 2
						if(nearestTargetDist < 0 || cur_dist < nearestTargetDist)
							nearestTargetDist = cur_dist + rand() * 2 - 1
							nearestTargetId = T.artifact_find.artifact_id
				else
					rel_remove(SSxenoarch, nameof(/datum/system/xenoarch::artifact_spawning_turfs), T)

			for(var/turf/simulated/mineral/T as anything in SSxenoarch.digsite_spawning_turfs)
				if(T.density && T.finds && T.finds.len)
					if(T.z == cur_turf.z)
						var/cur_dist = get_dist(cur_turf, T) * 2
						if(nearestSimpleTargetDist < 0 || cur_dist < nearestSimpleTargetDist)
							nearestSimpleTargetDist = cur_dist + rand() * 2 - 1
				else
					rel_remove(SSxenoarch, nameof(/datum/system/xenoarch::digsite_spawning_turfs), T)

		if(SSxenoarch && ((nearestTargetDist == -1) || (nearestSimpleTargetDist == -1)) && user.z && (ELAPSED(src, last_repopulation_time, CLOCK_WORLD) >= repopulation_delay))
			if(!(user.z in using_map.xenoarch_exempt_levels)) //We found no artifacts and our Z level is not spawn exempt. Time for random generation.
				STAMP(src, last_repopulation_time, CLOCK_WORLD)
				to_chat(user, "The [src] beeps and buzzes, a warning popping up on screen stating 'No artifacts detected on current wavelength. Swapping to different wavelength. Please try scanning momentarily.'")
				SSxenoarch.continual_generation(user)

		if(nearestTargetDist >= 0)
			to_chat(user, "Large artifact energy signature detected on wavelength '[nearestTargetId]' in a radius of [nearestTargetDist]m[nearestSimpleTargetDist > 0 ? "; small anomaly detected in a radius of [nearestSimpleTargetDist]m" : ""]")
		else if(nearestSimpleTargetDist >= 0)
			to_chat(user, "Small anomaly detected in a radius of [nearestSimpleTargetDist]m.")
		else
			to_chat(user, "Background radiation levels detected.")
	else
		to_chat(user, "Scanning array is recharging.")

MATERIAL_MIX(/obj/item/depth_scanner, list(MAT_STEEL = 1000,MAT_GLASS = 1000))
/obj/item/depth_scanner
	name = "depth analysis scanner"
	desc = "Used to check spatial depth and density of rock outcroppings."
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "depth_scanner"
	item_state = "analyzer"
	w_class = ITEMSIZE_SMALL
	/// Owned: the depth scans this scanner recorded.
	var/list/positive_locations //: list(/datum/depth_scan)
	/// Relation view: the selected scan (one of positive_locations).
	var/tmp/datum/depth_scan/current

CAPABILITIES(/obj/item/depth_scanner)
	configure(item_worn(slots = SLOT_BELT))
	owns_many(nameof(positive_locations))
	op("view_depth_scans", in_hand(), opens_ui())
	interface("XenoarchDepthScanner", state = nameof(GLOB.tgui_deep_inventory_state))
	ui_shape(theme = nullable(schema_text()), current = nullable(row(time = schema_text(), coords = schema_text(), depth = schema_text(), index = int(), material = schema_text())), positive_locations = list_of(row(index = int(), time = schema_text(), coords = schema_text())))
	without("ui_open")
	op("select", ui_act("select", arg("select", num())), then(PROC_REF(ui_act_select)))
	op("clear", ui_act("clear", arg("index", num(), optional = TRUE)), then(PROC_REF(ui_act_clear)))
	ref_one(nameof(current))

/datum/depth_scan
	var/time = "" as text
	var/coords = "" as text
	var/depth = "" as text
	var/record_index = 1 as num
	var/material = "unknown" as text

/obj/item/depth_scanner/proc/scan_atom(mob/user, atom/A) as null
	act_message(user, A, others = span_bold("%U%") + " scans %T%, the air around them humming gently.")

	if(istype(A, /turf/simulated/mineral))
		var/turf/simulated/mineral/M = A
		if((M.finds && M.finds.len) || M.artifact_find)

			//create a new scanlog entry
			var/datum/depth_scan/D = new()
			D.coords = "[M.x]:[M.y]:[M.z]"
			D.time = stationtime2text()
			D.record_index = length(positive_locations) + 1
			D.material = M.mineral() ? M.mineral().display_name : "Rock"

			//find the first artifact and store it
			if(M.finds.len)
				var/datum/find/F = M.finds[1]
				D.depth = "[F.excavation_required]"
				D.material = get_responsive_reagent(F.find_type)

			rel_add(src, nameof(positive_locations), D)

			to_chat(user, span_notice("[icon2html(src, user.client)] [src] pings."))

	else if(istype(A, /obj/structure/boulder))
		var/obj/structure/boulder/B = A
		if(B.artifact_find())
			//create a new scanlog entry
			var/datum/depth_scan/D = new()
			D.coords = "[B.x]:[B.y]:[B.z]"
			D.time = stationtime2text()
			D.record_index = length(positive_locations) + 1

			//these values are arbitrary
			D.depth = "[rand(150, 200)]"

			rel_add(src, nameof(positive_locations), D)

			to_chat(user, span_notice("[icon2html(src, user.client)] [src] pings [pick("madly","wildly","excitedly","crazily")]!"))

/obj/item/depth_scanner/ui_static_data(datum/act/eval/A)
	. = ..()
	.["theme"] = robot_holder_theme(src)

/// /obj/item/depth_scanner's window data.
/obj/item/depth_scanner/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = num|text))|list(text = num|text)|null) */ = list()

	data["current"] = null
	if(current())
		var/material_name = "Unknown"
		var/index = GLOB.responsive_carriers.Find(current().material)
		if(index > 0 && index <= LAZYLEN(GLOB.finds_as_strings))
			material_name = GLOB.finds_as_strings[index]
		data["current"] = list(
			"time" = current().time,
			"coords" = current().coords,
			"depth" = current().depth,
			"index" = current().record_index,
			"material" = material_name,
		)

	var/list/plocs /*: list(list(text = num|text)) */ = list()
	data["positive_locations"] = plocs
	for(var/i in 1 to LAZYLEN(positive_locations))
		var/datum/depth_scan/D = LAZYACCESS(positive_locations, i)
		plocs.Add(list(list(
			"index" = i,
			"time" = D.time,
			"coords" = D.coords,
		)))

	return data

/obj/item/depth_scanner/proc/ui_act_select(datum/act/op/A, select as num) as num
	var/index = select
	if(index && index <= LAZYLEN(positive_locations))
		rel_set(src, nameof(current), LAZYACCESS(positive_locations, index))
	return TRUE

/obj/item/depth_scanner/proc/ui_act_clear(datum/act/op/A, clear) as num
	var/index = clear
	if(index)
		if(index <= LAZYLEN(positive_locations))
			var/datum/depth_scan/D = LAZYACCESS(positive_locations, index)
			rel_clear(src, nameof(current))
			rel_remove(src, nameof(/obj/item/depth_scanner::positive_locations), D) // deletes the scan
	else
		rel_clear(src, nameof(current))
		rel_clear(src, nameof(/obj/item/depth_scanner::positive_locations))
	return TRUE

MATERIAL_MIX(/obj/item/beacon_locator, list(MAT_STEEL = 1000,MAT_GLASS = 500))
/obj/item/beacon_locator
	name = "locater device"
	desc = "Used to scan and locate signals on a particular frequency."
	icon = 'icons/obj/device.dmi'
	icon_state = "pinoff"	//pinonfar, pinonmedium, pinonclose, pinondirect, pinonnull
	item_state = "electronic"
	var/frequency = PUB_FREQ as num

/// Points at its target (or counts a reset) every 2 s while tracking; idle, it sleeps.
/obj/item/beacon_locator/var/scan_ticks = 0 as num
/obj/item/beacon_locator/var/tmp/obj/item/radio/target_radio
/// Scanning for a beacon or tracking one: derived from scan_ticks and target_radio.
/obj/item/beacon_locator/proc/locating() /*returns: num|/obj/item/radio*/
	return scan_ticks || target_radio

/obj/item/beacon_locator/proc/beacon_locator_step(datum/act/timer/A) as null
	if(!target_radio() && !scan_ticks)
		return // the tracked beacon is gone
	if(target_radio())
		set_dir(exterior_get_dir(src,target_radio()))
		switch(exterior_dist(src,target_radio()))
			if(0 to 3)
				set_icon_state("pinondirect")
			if(4 to 10)
				set_icon_state("pinonclose")
			if(11 to 30)
				set_icon_state("pinonmedium")
			if(31 to INFINITY)
				set_icon_state("pinonfar")
	else
		if(scan_ticks)
			set_icon_state("pinonnull")
			set_scan_ticks(scan_ticks + 1)
			if(prob(scan_ticks * 10))
				//scan radios in the world to try and find one
				var/turf/T = get_turf(src)
				var/cur_dist = 999
				for(var/obj/item/radio/beacon/R in REGISTRY_MEMBERS(REGISTRY_BEACONS))
					if(R.z == T.z && R.frequency == src.frequency)
						var/check_dist = get_dist(T,R)
						if(check_dist < cur_dist)
							cur_dist = check_dist
							rel_set(src, nameof(target_radio), R)

				set_scan_ticks(0)
				if(target_radio())
					T.visible_message("[icon2html(src,exterior_viewers(src))] [src] [pick("chirps","chirrups","cheeps")] happily.")
				else
					T.visible_message("[icon2html(src,exterior_viewers(src))] [src] [pick("chirps","chirrups","cheeps")] sadly.")
		else
			set_icon_state("pinoff")


CAPABILITIES(/obj/item/beacon_locator)
	ref_one(nameof(target_radio))
	every(2 SECONDS, then(PROC_REF(beacon_locator_step)))
	op("interaction_open", in_hand(), label("Open"), then(PROC_REF(interaction_open)))
	interface("BeaconLocator", state = nameof(GLOB.tgui_inventory_state))
	ui_shape(scan_ticks = int(), rawfreq = num(), degrees = nullable(int()), minFrequency = num(), maxFrequency = num())
	op("reset_tracking", ui_act("reset_tracking"), then(PROC_REF(ui_act_reset_tracking)))
	op("setFrequency", ui_act("setFrequency", arg("freq", num())), then(PROC_REF(ui_act_setfrequency)))

/// Old attack_self: open the interface.
/obj/item/beacon_locator/proc/interaction_open(datum/act/op/A) as num
	var/mob/user = A.actor
	tgui_interact(user)
	return TRUE

/obj/item/beacon_locator/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["scan_ticks"] = scan_ticks
	data["rawfreq"] = frequency
	var/list/merged_1 /*: list(text = null|num) */ = ui_data_obj_item_beacon_locator(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/beacon_locator's window data.
/obj/item/beacon_locator/proc/ui_data_obj_item_beacon_locator(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = null|num)*/
	var/list/data /*: list(text = null|num) */ = list()

	data["degrees"] = null
	if(target_radio())
		data["degrees"] = round(Get_Angle(get_turf(src), get_turf(target_radio())))

	data["minFrequency"] = RADIO_LOW_FREQ
	data["maxFrequency"] = RADIO_HIGH_FREQ

	return data

/obj/item/beacon_locator/proc/ui_act_reset_tracking(datum/act/op/A) as num
	rel_clear(src, nameof(/obj/item/beacon_locator::target_radio))
	set_scan_ticks(1)
	return TRUE

/obj/item/beacon_locator/proc/ui_act_setfrequency(datum/act/op/A, freq as num) as num
	var/new_frequency = (freq)
	new_frequency = sanitize_frequency(new_frequency, RADIO_LOW_FREQ, RADIO_HIGH_FREQ)
	set_frequency(new_frequency)
	return TRUE

MATERIAL_MIX(/obj/item/xenoarch_multi_tool, list(MAT_STEEL = 2665,MAT_GLASS = 1330))
/obj/item/xenoarch_multi_tool
	name = "xenoarcheology multitool"
	desc = "Has the features of the Alden-Saraspova counter, a measuring tape, and a depth analysis scanner all in one!"
	icon_state = "ano_scanner2"
	item_state = "lampgreen"
	icon = 'icons/obj/xenoarchaeology.dmi'
	w_class = ITEMSIZE_SMALL
	var/mode = 1 as num //Start off scanning. 1 = scanning, 0 = measuring
	var/obj/item/ano_scanner/anomaly_scanner = null
	var/obj/item/depth_scanner/depth_scanner = null

CAPABILITIES(/obj/item/xenoarch_multi_tool)
	configure(item_worn(slots = SLOT_BELT))
	owns_one(nameof(anomaly_scanner), starts = /obj/item/ano_scanner)
	owns_one(nameof(depth_scanner), starts = /obj/item/depth_scanner)
	op("view_depth_scans", in_hand(), then(PROC_REF(depth_requested)))
	op("swap_functionality", inputs(hand(), menu(button = "Swap Functionality")), answers(INTENT_TOGGLE), when(carried()), label("Swap Functionality"), needs(req_adjacent(), req_capable(), req(PROC_REF(operator_living), because = MSG(op/not_available))), then(PROC_REF(functionality_swapped)))
	op("scan_anomalies", menu(button = "Scan for Anomalies"), label("Scan for Anomalies"), needs(carried(), req_adjacent(), req_capable(), req(PROC_REF(operator_living), because = MSG(op/not_available))), then(PROC_REF(anomalies_requested)))




/obj/item/xenoarch_multi_tool/proc/operator_living(datum/act/op/A) /*returns: path*/
	return (isliving(A.actor)) ? null : MSG(op/not_available)

/obj/item/xenoarch_multi_tool/proc/depth_requested(datum/act/op/A) as num
	depth_scanner.tgui_interact(A.actor)
	return OP_OK

/obj/item/xenoarch_multi_tool/proc/functionality_swapped(datum/act/op/A) as num
	set_mode(!mode)
	if(mode)
		to_chat(A.actor, "The device will now scan for artifacts.")
	else
		to_chat(A.actor, "The device will now measure depth dug.")
	return OP_OK

/obj/item/xenoarch_multi_tool/proc/anomalies_requested(datum/act/op/A) as num
	anomaly_scanner.interact(A.actor)
	return OP_OK


/// Accessor for the target_radio var.
/obj/item/beacon_locator/proc/target_radio() as /obj/item/radio
	return target_radio

/// Accessor for the current var.
/obj/item/depth_scanner/proc/current() as /datum/depth_scan
	return current
