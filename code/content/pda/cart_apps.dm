/datum/data/pda/app/status_display
	name = "Status Display"
	icon = "list-alt"
	template = "pda_status_display"
	category = "Utilities"

	var/message1 as text|null	// used for status_displays
	var/message2 as text|null

/datum/data/pda/app/status_display/update_ui(mob/user, list/data /*: list(text = json) */)
	data["records"] = list(
		"message1" = message1 ? message1 : "(none)",
		"message2" = message2 ? message2 : "(none)")

CAPABILITIES(/datum/data/pda/app/status_display)
	op("Status", ui_act("Status", arg("alert"), arg("statdisp", schema_text(4096))), asks(/datum/prompt/text, fields = list("question" = "Line 1", "title" = "Enter Message Text", "default" = computed(PROC_REF(status_line1_default)), "timeout" = 0), step = "k26", when_proc = PROC_REF(status_sets_line1)), asks(/datum/prompt/text, fields = list("question" = "Line 2", "title" = "Enter Message Text", "default" = computed(PROC_REF(status_line2_default)), "timeout" = 0), step = "k28", when_proc = PROC_REF(status_sets_line2)), then(PROC_REF(ui_act_status)))

/datum/data/pda/app/status_display/proc/ui_act_status(datum/act/op/A, alert as text, statdisp as text) as num
	switch(statdisp)
		if("message")
			post_status("message", message1, message2)
		if("alert")
			post_status("alert", alert)
		if("setmsg1")
			var/_answer_k26 = A.step_value("k26")
			if(isnull(_answer_k26))
				return
			set_message1(text_or_null(_answer_k26))
		if("setmsg2")
			var/_answer_k28 = A.step_value("k28")
			if(isnull(_answer_k28))
				return
			set_message2(text_or_null(_answer_k28))
		else
			post_status(statdisp)
	return TRUE

/datum/data/pda/app/status_display/proc/status_sets_line1(datum/act/op/A) as num
	return A.args["statdisp"] == "setmsg1"

/datum/data/pda/app/status_display/proc/status_sets_line2(datum/act/op/A) as num
	return A.args["statdisp"] == "setmsg2"

/datum/data/pda/app/status_display/proc/status_line1_default(datum/act/op/A) as text
	return message1

/datum/data/pda/app/status_display/proc/status_line2_default(datum/act/op/A) as text
	return message2

/datum/data/pda/app/status_display/proc/post_status(command as text, data1 as text, data2 as text) as null
	var/datum/radio_frequency/frequency = SSradio.return_frequency(1435)
	if(!frequency)
		return

	var/datum/signal/status_signal = new
	rel_set(status_signal, nameof(status_signal.source), src)
	status_signal.transmission_method = 1
	status_signal.data["command"] = command

	switch(command)
		if("message")
			status_signal.data["msg1"] = data1
			status_signal.data["msg2"] = data2
			var/mob/user = pda().forensic_data?.get_lastprint()
			if(isliving(pda().loc))
				user = pda().loc
			log_admin("STATUS: [user] set status screen with [pda()]. Message: [data1] [data2]")
			message_admins("STATUS: [user] set status screen with [pda()]. Message: [data1] [data2]")

		if("alert")
			status_signal.data["picture_state"] = data1

	frequency.post_signal(src, status_signal)

/datum/data/pda/app/signaller
	name = "Signaler System"
	icon = "rss"
	template = "pda_signaller"
	category = "Utilities"

/datum/data/pda/app/signaller/update_ui(mob/user, list/data /*: list(text = json) */)
	if(pda().cartridge && istype(pda().cartridge.radio, /obj/item/radio/integrated/signal))
		var/obj/item/radio/integrated/signal/R = pda().cartridge.radio
		data["frequency"] = R.frequency
		data["minFrequency"] = RADIO_LOW_FREQ
		data["maxFrequency"] = RADIO_HIGH_FREQ
		data["code"] = R.code

/// The cartridge's signaller radio, if it has one.
/datum/data/pda/app/signaller/proc/signal_radio() as /obj/item/radio/integrated
	if(pda().cartridge && istype(pda().cartridge.radio, /obj/item/radio/integrated/signal))
		return pda().cartridge.radio
	return null

CAPABILITIES(/datum/data/pda/app/signaller)
	op("signal", ui_act("signal"), then(PROC_REF(ui_act_signal)))
	op("freq", ui_act("freq", arg("freq", num())), then(PROC_REF(ui_act_freq)))
	op("code", ui_act("code", arg("code", int(1, 100))), then(PROC_REF(ui_act_code)))
	op("reset", ui_act("reset", arg("reset", schema_text(16))), then(PROC_REF(ui_act_reset)))
/datum/data/pda/app/signaller/proc/ui_act_signal(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/radio/integrated/signal/R = signal_radio()
	R?.send_signal("ACTIVATE", user)

/datum/data/pda/app/signaller/proc/ui_act_freq(datum/act/op/A, freq as num) as num
	var/obj/item/radio/integrated/signal/R = signal_radio()
	if(!R)
		return
	var/frequency = unformat_frequency(freq)
	frequency = sanitize_frequency(frequency, RADIO_LOW_FREQ, RADIO_HIGH_FREQ)
	R.set_frequency(frequency)
	return TRUE

/datum/data/pda/app/signaller/proc/ui_act_code(datum/act/op/A, code as num) as num
	var/obj/item/radio/integrated/signal/R = signal_radio()
	if(!R || isnull(code))
		return
	R.set_code(code)
	return TRUE

/datum/data/pda/app/signaller/proc/ui_act_reset(datum/act/op/A, reset as text) as num
	var/obj/item/radio/integrated/signal/R = signal_radio()
	if(!R)
		return
	if(reset == "freq")
		R.set_frequency(initial(R.frequency))
	else
		R.set_code(initial(R.code))
	return TRUE

/datum/data/pda/app/power
	name = "Power Monitor"
	icon = "exclamation-triangle"
	template = "pda_power"
	category = "Engineering"

	var/datum/tgui_module/power_monitor/power_monitor

CAPABILITIES(/datum/data/pda/app/power)
	interface(null, forwards = nameof(power_monitor)) // every other action is the embedded power monitor's
	without("ui_open")
	op("Back", ui_act(), then(PROC_REF(ui_act_back)))
	owns_one(nameof(power_monitor), /datum/tgui_module/power_monitor)

/datum/data/pda/app/power/New()
	rel_set(src, nameof(power_monitor), new /datum/tgui_module/power_monitor(src))
	. = ..()


/datum/data/pda/app/power/update_ui(mob/user, list/data /*: list(text = json) */)
	data.Add(power_monitor.tgui_data(user))

/datum/data/pda/app/power/proc/ui_act_back(datum/act/op/A) as num
	power_monitor.active_sensor = null
	return OP_OK

/datum/data/pda/app/crew_records
	var/tmp/datum/data/record/general_records

/datum/data/pda/app/crew_records/update_ui(mob/user, list/data /*: list(text = json) */)
	var/list/records[0]

	if(general_records() && (general_records() in GLOB.data_core.general))
		data["records"] = records
		records["general"] = general_records().fields
		return records
	else
		for(var/datum/data/record/R as anything in sortRecord(GLOB.data_core.general))
			if(R)
				records += list(list(name = R.fields["name"], "ref" = handle_of(R)))
		data["recordsList"] = records
		data["records"] = null
		return null

CAPABILITIES(/datum/data/pda/app/crew_records)
	op("Back", ui_act(), then(PROC_REF(ui_act_back)))
	op("Records", ui_act("Records", arg("target", schema_ref(/datum/data/record))), then(PROC_REF(ui_act_records)))
	ref_one(nameof(general_records))

/datum/data/pda/app/crew_records/proc/ui_act_records(datum/act/op/A, target /*: /datum/data/record */) as num
	if(isnull(target))
		return FALSE
	var/datum/data/record/R = target
	if(R && (R in GLOB.data_core.general))
		load_records(R)
	return TRUE

/datum/data/pda/app/crew_records/proc/ui_act_back(datum/act/op/A) as num
	rel_clear(src, nameof(/datum/data/pda/app/crew_records::general_records))
	set_has_back(0)
	return OP_OK

/datum/data/pda/app/crew_records/proc/load_records(datum/data/record/R) as null
	rel_set(src, nameof(general_records), R)
	set_has_back(1)

/datum/data/pda/app/crew_records/medical
	name = "Medical Records"
	icon = "heartbeat"
	template = "pda_medical"
	category = "Medical"

	var/tmp/datum/data/record/medical_records

/datum/data/pda/app/crew_records/medical/update_ui(mob/user, list/data /*: list(text = json) */)
	var/list/records = ..()
	if(!records)
		return

	if(medical_records() && (medical_records() in GLOB.data_core.medical))
		records["medical"] = medical_records().fields

	return records

/datum/data/pda/app/crew_records/medical/load_records(datum/data/record/R)
	..(R)
	for(var/datum/data/record/E as anything in GLOB.data_core.medical)
		if(E && (E.fields["name"] == R.fields["name"] || E.fields["id"] == R.fields["id"]))
			rel_set(src, nameof(medical_records), E)
			break

/datum/data/pda/app/crew_records/security
	name = "Security Records"
	icon = "tags"
	template = "pda_security"
	category = "Security"

	var/tmp/datum/data/record/security_records

/datum/data/pda/app/crew_records/security/update_ui(mob/user, list/data /*: list(text = json) */)
	var/list/records = ..()
	if(!records)
		return

	if(security_records() && (security_records() in GLOB.data_core.security))
		records["security"] = security_records().fields

	return records

/datum/data/pda/app/crew_records/security/load_records(datum/data/record/R)
	..(R)
	for(var/datum/data/record/E as anything in GLOB.data_core.security)
		if(E && (E.fields["name"] == R.fields["name"] || E.fields["id"] == R.fields["id"]))
			rel_set(src, nameof(security_records), E)
			break

/datum/data/pda/app/supply
	name = "Supply Records"
	icon = "file-word-o"
	template = "pda_supply"
	category = "Quartermaster"

/datum/data/pda/app/supply/update_ui(mob/user, list/data /*: list(text = json) */)
	var/supplyData[0]
	var/datum/shuttle/autodock/ferry/supply/shuttle = SSsupply.cargo_shuttle()
	if (shuttle)
		supplyData["shuttle_moving"] = shuttle.has_arrive_time()
		supplyData["shuttle_eta"] = shuttle.eta_minutes()
		supplyData["shuttle_loc"] = shuttle.at_station() ? "Station" : "Dock"
	var/supplyOrderCount = 0
	var/supplyOrderData[0]
	for(var/datum/supply_order/SO as anything in supply_shoppinglist())

		supplyOrderCount++
		supplyOrderData[++supplyOrderData.len] = list("Number" = SO.ordernum, "Name" = html_encode(SO.supply_pack_of().name), "ApprovedBy" = SO.approved_by, "Comment" = html_encode(SO.comment))

	supplyData["approved"] = supplyOrderData
	supplyData["approved_count"] = supplyOrderCount

	var/requestCount = 0
	var/requestData[0]
	for(var/datum/supply_order/SO as anything in supply_order_history())
		if(SO.status != SUP_ORDER_REQUESTED)
			continue

		requestCount++
		requestData[++requestData.len] = list("Number" = SO.ordernum, "Name" = html_encode(SO.supply_pack_of().name), "OrderedBy" = SO.ordered_by, "Comment" = html_encode(SO.comment))

	supplyData["requests"] = requestData
	supplyData["requests_count"] = requestCount

	data["supply"] = supplyData

/datum/data/pda/app/janitor
	name = "Custodial Locator"
	icon = "trash-alt-o"
	template = "pda_janitor"
	category = "Utilities"

/datum/data/pda/app/janitor/update_ui(mob/user, list/data /*: list(text = json) */)
	var/JaniData[0]
	var/turf/cl = get_turf(pda())

	// The PDA's place as a locator reads it (gps_place(): on the exterior route the canonical cell on its deck's level, else x, y, z); null with
	// no turf (no position: the window says so, and lists nothing).
	var/list/here /*: tuple(text, text, num) */ = cl ? gps_place(cl) : null
	JaniData["user_loc"] = here ? list("x" = locator_coord(here[1]), "y" = locator_coord(here[2])) : null

	var/MopData[0]
	var/BucketData[0]
	var/CbotData[0]
	var/CartData[0]
	var/list/crossed /*: list(/turf) */ = list() // rows on this level across a route seam, for the log
	if(cl)
		for(var/obj/item/mop/M in REGISTRY_MEMBERS(REGISTRY_MOPS))//GLOB.janitorial_equipment)
			var/list/row /*: list(text = num|text) */ = locator_row(cl, M, crossed)
			if(row)
				row["status"] = M.reagents.total_volume ? "Wet" : "Dry"
				MopData[++MopData.len] = row

		for(var/obj/structure/mopbucket/B in REGISTRY_MEMBERS(REGISTRY_MOP_BUCKETS))//GLOB.janitorial_equipment)
			var/list/row /*: list(text = num|text) */ = locator_row(cl, B, crossed)
			if(row)
				row["volume"] = B.reagents.total_volume
				row["max_volume"] = B.reagents.maximum_volume
				BucketData[++BucketData.len] = row

		for(var/mob/living/bot/cleanbot/B in REGISTRY_MEMBERS(REGISTRY_MOBS))
			var/list/row /*: list(text = num|text) */ = locator_row(cl, B, crossed)
			if(row)
				row["status"] = B.on ? "Online" : "Offline"
				CbotData[++CbotData.len] = row

		for(var/obj/structure/janitorialcart/B in REGISTRY_MEMBERS(REGISTRY_JANITORIAL_CARTS))//GLOB.janitorial_equipment)
			var/list/row /*: list(text = num|text) */ = locator_row(cl, B, crossed)
			if(row)
				row["volume"] = B.mybucket?.reagents.total_volume || 0
				row["max_volume"] = B.mybucket?.reagents.maximum_volume || 0
				CartData[++CartData.len] = row

	if(length(crossed))
		log_mapping("exterior: PDA custodial locator at z[cl.z] [cl.x],[cl.y] (place [here[1]],[here[2]] on z[here[3]]) lists [length(crossed)] item(s) on its level across a seam, by their canonical places")

	JaniData["mops"] = MopData.len ? MopData : null
	JaniData["buckets"] = BucketData.len ? BucketData : null
	JaniData["cleanbots"] = CbotData.len ? CbotData : null
	JaniData["carts"] = CartData.len ? CartData : null
	data["janitor"] = JaniData

/// The row for A as the PDA at turf `from` locates it: its place (gps_place()) and its direction (gps_offset(): through the exterior route's
/// seams, else the raw offset on one z, as get_dir() named it). Null when A has no turf or is on another level. A row across a seam adds its turf
/// to `crossed`.
/datum/data/pda/app/janitor/proc/locator_row(turf/from, atom/A, list/crossed /*: list(/turf) */) as /list /*returns: list(text = num|text)*/
	var/turf/T = get_turf(A)
	if(!T)
		return null
	var/list/offset /*: list(num) */ = gps_offset(from, T)
	if(!offset)
		return null
	if(T.z != from.z)
		crossed += T
	var/list/there /*: tuple(text, text, num) */ = gps_place(T)
	return list("x" = locator_coord(there[1]), "y" = locator_coord(there[2]), "dir" = uppertext(dir2text(exterior_dir_of(offset[1], offset[2]))))

/// One coordinate of a place (gps_place()) for the window: a number wherever it is one (always off the route), else its "page:cell" text.
/datum/data/pda/app/janitor/proc/locator_coord(coord as text) as num|text
	var/n = gps_place_number(coord)
	return isnull(n) ? coord : n

/// The general_records this refers to (a relation view: null once that is deleted).
/datum/data/pda/app/crew_records/proc/general_records() as /datum/data/record
	return general_records

/// The medical_records this refers to (a relation view: null once that is deleted).
/datum/data/pda/app/crew_records/medical/proc/medical_records() as /datum/data/record
	return medical_records

/// The security_records this refers to (a relation view: null once that is deleted).
/datum/data/pda/app/crew_records/security/proc/security_records() as /datum/data/record
	return security_records

CAPABILITIES(/datum/data/pda/app/crew_records/medical)
	ref_one(nameof(medical_records))

CAPABILITIES(/datum/data/pda/app/crew_records/security)
	ref_one(nameof(security_records))
