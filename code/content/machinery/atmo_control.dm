// LINDA atmospherics rewrite (commit 6fdac16ef1). gas_mixture var accesses (e.g. mix.total_moles) converted to proc calls (mix.total_moles()) for the LINDA engine API. Bulk rewrite by tools/verdigris/linda_rewrite_fluff_atmos.py.
// Bracketed at file-header rather than per-hunk because the
// edits are mechanical and span the whole file; the commit SHA
// is the source of truth for per-line diff context.

#define SENSOR_PRESSURE		(1<<0)
#define SENSOR_TEMPERATURE	(1<<1)
#define SENSOR_O2			(1<<2)
#define SENSOR_PHORON		(1<<3)
#define SENSOR_N2			(1<<4)
#define SENSOR_CO2			(1<<5)
#define SENSOR_N2O			(1<<6)
#define SENSOR_CH4			(1<<7)

/obj/machinery/air_sensor
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "gsensor1"
	name = "Gas Sensor"
	desc = "Senses atmospheric conditions."

	anchored = TRUE

	var/id_tag //: text|null
	var/frequency = PUMPS_FREQ as num

	on = 1
	var/output = 3 as num
	//Flags:
	// 1 for pressure
	// 2 for temperature
	// Output >= 4 includes gas composition
	// 4 for oxygen concentration
	// 8 for phoron concentration
	// 16 for nitrogen concentration
	// 32 for carbon dioxide concentration

	var/datum/radio_frequency/radio_connection

/// The look (the draw sweep: from its template).
/obj/machinery/air_sensor/draw(datum/look/look)
	..()
	look.state("gsensor[on]")


/// What the sensor reports from `air_sample`, at the resolution it broadcasts.
/obj/machinery/air_sensor/proc/sensor_readings(datum/gas_mixture/air_sample) as /list /*returns: list(text = num|text)*/
	var/list/readings /*: list(text = num|text) */ = list()
	if(!air_sample)
		return readings
	if(output&1)
		readings["pressure"] = num2text(round(air_sample.return_pressure(),0.1),)
	if(output&2)
		readings["temperature"] = round(air_sample.return_temperature(),0.1)
	if(output>4)
		var/total_moles = air_sample.total_moles()
		if(total_moles > 0)
			if(output&4)
				readings[GAS_O2] = round(100*LINDA_GAS_AMT(air_sample, GAS_O2)/total_moles,0.1)
			if(output&8)
				readings[GAS_PHORON] = round(100*LINDA_GAS_AMT(air_sample, GAS_PHORON)/total_moles,0.1)
			if(output&16)
				readings[GAS_N2] = round(100*LINDA_GAS_AMT(air_sample, GAS_N2)/total_moles,0.1)
			if(output&32)
				readings[GAS_CO2] = round(100*LINDA_GAS_AMT(air_sample, GAS_CO2)/total_moles,0.1)
			if(output&64)
				readings[GAS_CH4] = round(100*LINDA_GAS_AMT(air_sample, GAS_CH4)/total_moles,0.1)
		else
			readings[GAS_O2] = 0
			readings[GAS_PHORON] = 0
			readings[GAS_N2] = 0
			readings[GAS_CO2] = 0
			readings[GAS_CH4] = 0
	return readings

/// The broadcast, flattened: the sensor's gas watch wakes it only when this changes.
/obj/machinery/air_sensor/proc/current_reading_signature() as text
	return list2params(sensor_readings(return_air()))

// The sensor broadcasts what it reads when it is placed and again whenever the rounded readings it sends change: a gas watch on the air it
// stands in hears every change, and the broadcast goes out only when the readings differ from the last one sent.
CAPABILITIES(/obj/machinery/air_sensor)
	radio_listen(freq = nameof(frequency), via = PROC_REF(set_frequency)) // its radio follows its frequency from init
	gas_watch(changed = PROC_REF(air_changed))
	after_init(0, then(PROC_REF(broadcast_after_init)))
	op("unfasten", tool(TOOL_WRENCH), wait(0), label("Unfasten"), then(PROC_REF(unfastened)))
	op("configure", tool(TOOL_MULTITOOL), wait(0), label("Configure"),
		asks(/datum/prompt/choice, fields = list("title" = "Options!", "question" = computed(PROC_REF(options_question)), "choices" = computed(PROC_REF(option_names)), "timeout" = 0), step = "option"),
		asks(/datum/prompt/text, fields = list("title" = "Set ID Tag", "question" = computed(PROC_REF(tag_question)), "default" = computed(PROC_REF(tag_default)), "max_len" = MAX_NAME_LEN, "timeout" = 0), step = "tag", when_proc = PROC_REF(saving_to_buffer)),
		then(PROC_REF(option_chosen)))
	ref_one(nameof(radio_connection), /datum/radio_frequency)

/obj/machinery/air_sensor
	/// The readings of the last broadcast (list2params), so an unchanged reading is not sent again.
	var/tmp/last_broadcast as text|null

/// Broadcasts the readings now, whether or not they changed.
/obj/machinery/air_sensor/proc/broadcast_readings() as null
	last_broadcast = current_reading_signature()
	if(!on || !radio_connection())
		return
	var/datum/signal/signal = new
	signal.transmission_method = TRANSMISSION_RADIO //radio signal
	signal.data["tag"] = id_tag
	signal.data["timestamp"] = TIME_NOW(CLOCK_WORLD)
	var/list/readings /*: list(text = num|text) */ = sensor_readings(return_air())
	for(var/key in readings)
		signal.data[key] = readings[key]
	signal.data["sigtype"]="status"
	radio_connection().post_signal(src, signal, radio_filter = RADIO_ATMOSIA)

/obj/machinery/air_sensor/proc/broadcast_after_init(datum/act/timer/A) as null
	broadcast_readings()

/// The air changed: a broadcast when what the sensor reports changed.
/obj/machinery/air_sensor/proc/air_changed(list/observation, index) as null
	if(current_reading_signature() != last_broadcast)
		broadcast_readings()

/obj/machinery/air_sensor/Moved(atom/old_loc, direction as num, forced = FALSE as num)
	. = ..()
	gas_watch_arm(src)
	broadcast_readings()

/obj/machinery/air_sensor/proc/set_frequency(new_frequency as num) as null
	SSradio.remove_object(src, frequency)
	frequency = new_frequency
	rel_set(src, nameof(radio_connection), SSradio.add_object(src, frequency, RADIO_ATMOSIA))
	last_broadcast = null

/obj/machinery/air_sensor/proc/unfastened(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/W = A.held
	playsound(src, sounds_of(W).use, 50, 1)
	act_message(user, src, MSG_SELF(span_notice("You have unfastened %T%.")), MSG_OTHERS("%U% unfastens %T%."), MSG_BLIND("You hear ratcheting."))
	var/obj/item/pipe_gsensor/gsensor = new /obj/item/pipe_gsensor(loc)
	gsensor.id_tag = id_tag
	gsensor.output = output
	replace_with(src, gsensor)
	play_sfx(src, SFX_ITEMS_DECONSTRUCT)

#define ONOFF_TOGGLE(flag) "\[[(output & flag) ? "YES" : "NO"]]"
/// The multitool menu: each reading with whether it is sent, and saving the sensor to the multitool's buffer.
/obj/machinery/air_sensor/proc/sensor_options() as /list /*returns: list(text = num|text)*/
	return list(
		"Pressure: [ONOFF_TOGGLE(SENSOR_PRESSURE)]" 		= SENSOR_PRESSURE,
		"Temperature: [ONOFF_TOGGLE(SENSOR_TEMPERATURE)]" 	= SENSOR_TEMPERATURE,
		"[GASNAME_O2]: [ONOFF_TOGGLE(SENSOR_O2)]" 			= SENSOR_O2,
		"[GASNAME_PHORON]: [ONOFF_TOGGLE(SENSOR_PHORON)]" 	= SENSOR_PHORON,
		"[GASNAME_N2]: [ONOFF_TOGGLE(SENSOR_N2)]" 			= SENSOR_N2,
		"[GASNAME_CO2]: [ONOFF_TOGGLE(SENSOR_CO2)]" 		= SENSOR_CO2,
		"[GASNAME_N2O]: [ONOFF_TOGGLE(SENSOR_N2O)]" 		= SENSOR_N2O,
		"[GASNAME_CH4]: [ONOFF_TOGGLE(SENSOR_CH4)]" 		= SENSOR_CH4,
		"-SAVE TO BUFFER-" = "multitool"
	)
#undef ONOFF_TOGGLE

/obj/machinery/air_sensor/proc/option_names(datum/act/op/A) as /list /*returns: list(text)*/
	. = list()
	for(var/name in sensor_options())
		. += name

/obj/machinery/air_sensor/proc/options_question(datum/act/op/A) as text
	return "[src] has an ID of \"[id_tag]\" and a frequency of [frequency]. What would you like to change?"

/obj/machinery/air_sensor/proc/tag_question(datum/act/op/A) as text
	return "Please insert an ID tag for [src], example 'burn_chamber'."

/obj/machinery/air_sensor/proc/tag_default(datum/act/op/A) as text
	return id_tag

/// The second question (the tag) is asked only when the first answer saves the sensor to the buffer.
/obj/machinery/air_sensor/proc/saving_to_buffer(datum/act/op/A) as num
	return sensor_options()[A.step_value("option")] == "multitool"

/obj/machinery/air_sensor/proc/option_chosen(datum/act/op/A) as null
	var/mob/user = A.actor
	var/choice = sensor_options()[A.step_value("option")]
	if(isnull(choice))
		return
	if(choice == "multitool")
		var/new_tag = A.step_value("tag")
		if(!new_tag)
			return
		id_tag = text_or_null(new_tag)
		var/obj/held_item = A.held
		if(istype(held_item, /obj/item/multitool))
			var/obj/item/multitool/M = held_item
			if(M.loc == user)
				rel_set(M, nameof(M.connectable), src)
				to_chat(user, span_notice("You save [src] into [M]'s buffer."))
		return
	set_output(output ^ choice)
	broadcast_readings()


/obj/machinery/computer/general_air_control

	icon_keyboard = "atmos_key"
	icon_screen = "tank"
	name = "Computer"
	desc = "Control atmospheric systems, remotely."
	var/frequency = PUMPS_FREQ as num
	var/list/sensors //: list(text = text)
	var/list/sensor_information //: list(text = list(text = json))
	var/datum/radio_frequency/radio_connection

/obj/machinery/computer/general_air_control/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num)
	return proximity_flag

/obj/machinery/computer/general_air_control/receive_signal(datum/signal/signal)
	if(!signal || signal.encryption) return

	var/id_tag = signal.data["tag"]
	if(!id_tag || !LAZYFIND(sensors, id_tag)) return

	set_sensor_information_at(id_tag, signal.data)

CAPABILITIES(/obj/machinery/computer/general_air_control)
	radio_listen(freq = nameof(frequency), via = PROC_REF(set_frequency)) // its radio follows its frequency from init
	interface("GeneralAtmoControl")
	op("configure", tool(TOOL_MULTITOOL), wait(0), label("Configure"),
		asks(/datum/prompt/choice, fields = list("title" = "Configuration", "question" = computed(PROC_REF(control_question)), "choices" = computed(PROC_REF(control_options)), "timeout" = 0), step = "option"),
		asks(/datum/prompt/choice/air_control_port, fields = list("title" = "Configuration", "question" = computed(PROC_REF(port_question)), "choices" = list("Set", "Clear", "Cancel"), "buttons" = TRUE, "tool" = computed(PROC_REF(control_tool)), "subject" = computed(PROC_REF(control_holder)), "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "port", keeps = ADJACENT | ALIVE, when_proc = PROC_REF(port_requested)),
		asks(/datum/prompt/choice/air_control_sensors, fields = list("title" = "Configuration", "question" = "Would you like to add or remove a sensor/meter?", "choices" = list("Add", "Remove", "Cancel"), "subject" = computed(PROC_REF(control_holder)), "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "sensor_action", keeps = ADJACENT | ALIVE, when_proc = PROC_REF(sensors_requested)),
		asks(/datum/prompt/text/air_control_sensor_name, fields = list("title" = "Name", "question" = "Enter a name for the Sensor/Meter.", "name_text" = TRUE, "device" = computed(PROC_REF(sensor_device)), "subject" = computed(PROC_REF(control_holder)), "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "sensor_name", keeps = ADJACENT | ALIVE, when_proc = PROC_REF(sensor_add_requested)),
		asks(/datum/prompt/choice, fields = list("title" = "Sensor/Meter Removal", "question" = "Select a sensor/meter to remove", "choices" = computed(PROC_REF(sensor_names)), "subject" = computed(PROC_REF(control_holder)), "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "sensor_remove", keeps = ADJACENT | ALIVE, when_proc = PROC_REF(sensor_remove_requested)),
		asks(/datum/prompt/yes_no/air_control_sensor_remove, fields = list("title" = "Warning", "question" = computed(PROC_REF(sensor_remove_question)), "sensor_names" = computed(PROC_REF(selected_sensor_names)), "to_remove" = computed(PROC_REF(selected_sensor_name)), "subject" = computed(PROC_REF(control_holder)), "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "sensor_confirm", keeps = ADJACENT | ALIVE, when_proc = PROC_REF(sensor_remove_requested)),
		asks(/datum/prompt/number, fields = list("title" = computed(PROC_REF(frequency_title)), "question" = computed(PROC_REF(frequency_question)), "default" = computed(PROC_REF(frequency_default)), "max_value" = RADIO_HIGH_FREQ, "min_value" = RADIO_LOW_FREQ, "subject" = computed(PROC_REF(control_holder)), "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 0), step = "frequency", keeps = ADJACENT | ALIVE, when_proc = PROC_REF(frequency_requested)),
		then(PROC_REF(control_option_op)))
	ui_shape(sensors = list_of(row()))
	ref_one(nameof(radio_connection), /datum/radio_frequency)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/air_management))

/obj/machinery/computer/general_air_control/ui_data(datum/act/eval/A)
	var/list/data = list()
	var/sensors_ui[0]
	if(length(sensors))
		for(var/id_tag in sensors)
			var/long_name = LAZYACCESS(sensors, id_tag)
			var/list/sensor_data = LAZYACCESS(sensor_information, id_tag)
			sensors_ui[++sensors_ui.len] = list("long_name" = long_name, "sensor_data" = sensor_data)
	else
		sensors_ui = null

	data["sensors"] = sensors_ui

	return data

/obj/machinery/computer/general_air_control/proc/set_frequency(new_frequency as num) as null
	SSradio.remove_object(src, frequency)
	frequency = new_frequency
	rel_set(src, nameof(radio_connection), SSradio.add_object(src, frequency, RADIO_ATMOSIA))

/// The multitool menu of a console (a console with ports adds Inlet and Outlet).
/obj/machinery/computer/general_air_control/proc/control_options(datum/act/op/A) as /list /*returns: list(text)*/
	return TYPE_TABLE_GET(src, air_control_menu)

/// The multitool menu's choices (constant per type).
TYPE_TABLE_DECLARE(/obj/machinery/computer/general_air_control, air_control_menu, list("Sensors", "Frequency", "Cancel"))
TYPE_TABLE(/obj/machinery/computer/general_air_control/large_tank_control, air_control_menu, list("Inlet", "Outlet", "Sensors", "Frequency", "Cancel"))
TYPE_TABLE(/obj/machinery/computer/general_air_control/supermatter_core, air_control_menu, list("Inlet", "Outlet", "Sensors", "Frequency"))

/obj/machinery/computer/general_air_control/proc/control_question(datum/act/op/A) as text
	return "[src] has a frequency of [frequency]. What would you like to change?"

/obj/machinery/computer/general_air_control/proc/port_requested(datum/act/op/A) as num
	return A.step_value("option") in list("Inlet", "Outlet")

/obj/machinery/computer/general_air_control/proc/sensors_requested(datum/act/op/A) as num
	return A.step_value("option") == "Sensors"

/obj/machinery/computer/general_air_control/proc/sensor_add_requested(datum/act/op/A) as num
	return A.step_value("sensor_action") == "Add"

/obj/machinery/computer/general_air_control/proc/sensor_remove_requested(datum/act/op/A) as num
	return A.step_value("sensor_action") == "Remove"

/obj/machinery/computer/general_air_control/proc/frequency_requested(datum/act/op/A) as num
	return A.step_value("option") == "Frequency"

/obj/machinery/computer/general_air_control/proc/control_holder(datum/act/op/A) as /obj/machinery/computer/general_air_control
	return src

/obj/machinery/computer/general_air_control/proc/control_tool(datum/act/op/A) as /obj/item
	return A.held

/obj/machinery/computer/general_air_control/proc/port_question(datum/act/op/A) as text
	var/port_name = lowertext(A.step_value("option"))
	return "Would you like to set an [port_name] or clear it?"

/// Captured when naming opens, not when the last answer arrives.
/obj/machinery/computer/general_air_control/proc/sensor_device(datum/act/op/A) as /obj/machinery
	var/obj/item/multitool/tool = A.held
	return tool?.connectable()

/obj/machinery/computer/general_air_control/proc/sensor_names(datum/act/op/A) as /list /*returns: list(text)*/
	var/list/names = list()
	for(var/tag in sensors)
		names[LAZYACCESS(sensors, tag)] = tag
	return names

/obj/machinery/computer/general_air_control/proc/selected_sensor_names(datum/act/op/A) as /list /*returns: list(text)*/
	var/datum/prompt/choice/R = A.step_answer("sensor_remove")
	return R.choices

/obj/machinery/computer/general_air_control/proc/selected_sensor_name(datum/act/op/A) as text
	return A.step_value("sensor_remove")

/obj/machinery/computer/general_air_control/proc/sensor_remove_question(datum/act/op/A) as text
	var/chosen = A.step_value("sensor_remove")
	return "Are you sure you want to remove the sensor/meter '[chosen]'?"

/obj/machinery/computer/general_air_control/proc/frequency_default(datum/act/op/A) as num
	return frequency

/obj/machinery/computer/general_air_control/proc/frequency_title(datum/act/op/A) as text
	return "[src] frequency"

/obj/machinery/computer/general_air_control/proc/frequency_question(datum/act/op/A) as text
	return "[src] has a frequency of [frequency]. What would you like it to be?"

/datum/prompt/choice/air_control_port
	var/obj/item/multitool/tool

CAPABILITIES(/datum/prompt/choice/air_control_port)
	ref_one(nameof(tool), /obj/item/multitool)

/// Opening the sensor submenu preserves its existing configuration tracing.
/datum/prompt/choice/air_control_sensors/prepare(datum/act/A)
	..()
	to_chat(answerer, "CONFIGURE SENSOR FUNC")

/datum/prompt/text/air_control_sensor_name
	var/obj/machinery/device
	recheck_on_open = TRUE

CAPABILITIES(/datum/prompt/text/air_control_sensor_name)
	ref_one(nameof(device), /obj/machinery)

/datum/prompt/text/air_control_sensor_name/recheck_extra()
	. = ..()
	if(.)
		return .
	if(!device || (!istype(device, /obj/machinery/meter) && !istype(device, /obj/machinery/air_sensor)))
		return "Error: No device in multitool buffer, or incompatible device is not a sensor or meter."
	return null

/datum/prompt/yes_no/air_control_sensor_remove
	var/list/sensor_names //: list(text)
	var/to_remove //: num|null

/obj/machinery/computer/general_air_control/proc/inlet_choice_made(datum/act/op/A) as num
	return OP_OK

/obj/machinery/computer/general_air_control/proc/outlet_choice_made(datum/act/op/A) as num
	return OP_OK

/obj/machinery/computer/general_air_control/proc/control_option_op(datum/act/op/A) as num
	var/mob/user = A.actor
	switch(A.step_value("option"))
		if("Inlet")
			return inlet_choice_made(A)
		if("Outlet")
			return outlet_choice_made(A)
		if("Frequency")
			var/new_frequency = A.step_value("frequency")
			if(new_frequency)
				set_frequency(sanitize_frequency(new_frequency, RADIO_LOW_FREQ, RADIO_HIGH_FREQ))
		if("Sensors")
			if(A.step_value("sensor_action") == "Add")
				var/datum/prompt/text/air_control_sensor_name/R = A.step_answer("sensor_name")
				var/obj/machinery/device = R.device
				var/device_name = R.value
				if(!device_name)
					to_chat(user, span_warning("Error: No name was given for [device]."))
					return OP_OK
				if(istype(device, /obj/machinery/air_sensor))
					var/obj/machinery/air_sensor/AS = device
					set_sensors_at(AS.id_tag, device_name)
				else
					var/obj/machinery/meter/M = device
					set_sensors_at(M.id, device_name)
				to_chat(user, span_notice("You have added the [device] to the [src] under the name [device_name]!"))
			else if(A.step_value("sensor_confirm"))
				var/datum/prompt/yes_no/air_control_sensor_remove/R = A.step_answer("sensor_confirm")
				remove_sensors(R.sensor_names[R.to_remove])
				to_chat(user, span_notice("Successfully removed sensor/meter with name [R.to_remove]"))
	return OP_OK

/obj/machinery/computer/general_air_control/large_tank_control
	icon = 'icons/obj/computer.dmi'
	frequency = PUBLIC_LOW_FREQ
	name = "Large Tank Computer"
	desc = "Controls various devices for managing a gas tank."
	var/input_tag as text|null
	var/output_tag as text|null
	var/list/input_info //: list(text = json)
	var/list/output_info //: list(text = json)
	var/input_flow_setting = 200 as num
	var/pressure_setting = ONE_ATMOSPHERE * 45 as num

CAPABILITIES(/obj/machinery/computer/general_air_control/large_tank_control)
	op("adj_pressure", ui_act("adj_pressure", arg("adj_pressure", num(0, 50*ONE_ATMOSPHERE))), then(PROC_REF(ui_act_adj_pressure)))
	op("adj_input_flow_rate", ui_act("adj_input_flow_rate", arg("adj_input_flow_rate", num(0, ATMOS_DEFAULT_VOLUME_PUMP + 500))), then(PROC_REF(ui_act_adj_input_flow_rate)))
	op("in_refresh_status", ui_act("in_refresh_status"), then(PROC_REF(ui_act_tank_command)))
	op("in_toggle_injector", ui_act("in_toggle_injector"), then(PROC_REF(ui_act_tank_command)))
	op("in_set_flowrate", ui_act("in_set_flowrate"), then(PROC_REF(ui_act_tank_command)))
	op("out_refresh_status", ui_act("out_refresh_status"), then(PROC_REF(ui_act_tank_command)))
	op("out_toggle_power", ui_act("out_toggle_power"), then(PROC_REF(ui_act_tank_command)))
	op("out_set_pressure", ui_act("out_set_pressure"), then(PROC_REF(ui_act_tank_command)))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/air_management/tank_control))

/obj/machinery/computer/general_air_control/large_tank_control/ui_data(datum/act/eval/A)
	var/list/data = ..()
	data["pressure_setting"] = pressure_setting

	data["tanks"] = 1

	if(input_info)
		data["input_info"] = list("power" = input_info["power"], "volume_rate" = round(input_info["volume_rate"], 0.1))
	else
		data["input_info"] = null

	if(output_info)
		data["output_info"] = list("power" = output_info["power"], "output_pressure" = output_info["internal"])
	else
		data["output_info"] = null

	data["input_flow_setting"] = round(input_flow_setting, 0.1)
	data["max_pressure"] = 50*ONE_ATMOSPHERE
	data["max_flowrate"] = ATMOS_DEFAULT_VOLUME_PUMP + 500

	return data

/obj/machinery/computer/general_air_control/large_tank_control/receive_signal(datum/signal/signal)
	if(!signal || signal.encryption) return

	var/id_tag = signal.data["tag"]

	if(input_tag == id_tag)
		set_input_info(signal.data)
	else if(output_tag == id_tag)
		set_output_info(signal.data)
	else
		..(signal)

/obj/machinery/computer/general_air_control/large_tank_control/proc/ui_act_adj_pressure(datum/act/op/A, adj_pressure as num) as num
	if(isnull(adj_pressure))
		return FALSE
	set_pressure_setting(adj_pressure)
	return TRUE

/obj/machinery/computer/general_air_control/large_tank_control/proc/ui_act_adj_input_flow_rate(datum/act/op/A, adj_input_flow_rate as num) as num
	if(isnull(adj_input_flow_rate))
		return FALSE
	set_input_flow_setting(adj_input_flow_rate) //default flow rate limit for air injectors
	return TRUE

/// The injector / vent commands: one radio signal each (the op's key says which).
/obj/machinery/computer/general_air_control/large_tank_control/proc/ui_act_tank_command(datum/act/op/A) as num
	if(!radio_connection())
		return FALSE
	var/datum/signal/signal = new
	signal.transmission_method = TRANSMISSION_RADIO //radio signal
	rel_set(signal, nameof(/datum/signal::source), src)
	switch(A.key)
		if("in_refresh_status")
			set_input_info(null)
			signal.data = list ("tag" = input_tag, "status" = 1)
		if("in_toggle_injector")
			set_input_info(null)
			signal.data = list ("tag" = input_tag, "power_toggle" = 1)
		if("in_set_flowrate")
			set_input_info(null)
			signal.data = list ("tag" = input_tag, "set_volume_rate" = "[input_flow_setting]")
		if("out_refresh_status")
			set_output_info(null)
			signal.data = list ("tag" = output_tag, "status" = 1)
		if("out_toggle_power")
			set_output_info(null)
			signal.data = list ("tag" = output_tag, "power_toggle" = 1)
		if("out_set_pressure")
			set_output_info(null)
			signal.data = list ("tag" = output_tag, "set_internal_pressure" = "[pressure_setting]")
	signal.data["sigtype"]="command"
	radio_connection().post_signal(src, signal, radio_filter = RADIO_ATMOSIA)
	return TRUE


/obj/machinery/computer/general_air_control/large_tank_control/outlet_choice_made(datum/act/op/A)
	var/datum/prompt/choice/air_control_port/R = A.step_answer("port")
	var/mob/user = A.actor
	var/obj/item/multitool/tool = R.tool
	switch(R.value)
		if ("Set")
			to_chat(user, span_notice("The buffer is [tool.connectable()]"))
			if (!istype(tool.connectable(), /obj/machinery/atmospherics/unary/vent_pump))
				to_chat(user, span_notice("Error: Buffer is either empty, or object in buffer is invalid. Device should be a Unary Vent."))
				return

			var/obj/machinery/atmospherics/unary/vent_pump/pump = tool.connectable()
			output_tag = pump.id_tag
			pump.set_external_pressure_bound(0)
			pump.external_pressure_bound_default = 0
			to_chat(user, span_notice("You have set the outlet!"))
			return

		if ("Clear")
			output_tag = null
			to_chat(user, span_notice("You have cleared the outlet!"))
			return

/obj/machinery/computer/general_air_control/large_tank_control/inlet_choice_made(datum/act/op/A)
	var/datum/prompt/choice/air_control_port/R = A.step_answer("port")
	var/mob/user = A.actor
	var/obj/item/multitool/tool = R.tool
	switch(R.value)
		if ("Set")
			if (!istype(tool.connectable(), /obj/machinery/atmospherics/unary/outlet_injector))
				to_chat(user, span_notice("Error: Buffer is either empty, or object in buffer is invalid. Device should be Injector"))
				return

			var/obj/machinery/atmospherics/unary/outlet_injector/injector = tool.connectable()
			input_tag = injector.id
			to_chat(user, span_notice("You have set the inlet"))
			return

		if ("Clear")
			input_tag = null
			to_chat(user, span_notice("You have cleared the inlet!"))
			return

/obj/machinery/computer/general_air_control/supermatter_core
	icon = 'icons/obj/computer.dmi'
	frequency = ENGINE_FREQ
	var/input_tag as text|null
	var/output_tag as text|null
	var/list/input_info //: list(text = json)
	var/list/output_info //: list(text = json)
	var/input_flow_setting = 700 as num
	var/pressure_setting = 100 as num

CAPABILITIES(/obj/machinery/computer/general_air_control/supermatter_core)
	op("adj_pressure", ui_act("adj_pressure", arg("adj_pressure", num(0, 10*ONE_ATMOSPHERE))), then(PROC_REF(ui_act_adj_pressure)))
	op("adj_input_flow_rate", ui_act("adj_input_flow_rate", arg("adj_input_flow_rate", num(0, ATMOS_DEFAULT_VOLUME_PUMP + 500))), then(PROC_REF(ui_act_adj_input_flow_rate)))
	op("in_refresh_status", ui_act("in_refresh_status"), then(PROC_REF(ui_act_tank_command)))
	op("in_toggle_injector", ui_act("in_toggle_injector"), then(PROC_REF(ui_act_tank_command)))
	op("in_set_flowrate", ui_act("in_set_flowrate"), then(PROC_REF(ui_act_tank_command)))
	op("out_refresh_status", ui_act("out_refresh_status"), then(PROC_REF(ui_act_tank_command)))
	op("out_toggle_power", ui_act("out_toggle_power"), then(PROC_REF(ui_act_tank_command)))
	op("out_set_pressure", ui_act("out_set_pressure"), then(PROC_REF(ui_act_tank_command)))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/air_management/supermatter_core))

/obj/machinery/computer/general_air_control/supermatter_core/ui_data(datum/act/eval/A)
	var/list/data = ..()
	data["pressure_setting"] = pressure_setting
	data["core"] = 1

	if(input_info)
		data["input_info"] = list("power" = input_info["power"], "volume_rate" = round(input_info["volume_rate"], 0.1))
	else
		data["input_info"] = null

	if(output_info)
		// Yes, TECHNICALLY this is not output pressure, it's a pressure LIMIT. HOWEVER. The fact that the UI uses "output_pressure"
		// in EXACTLY THE SAME WAY as "pressure_limit" means this should just pass it as the other fucking data argument because holy shit what the
		// fuck
		data["output_info"] = list("power" = output_info["power"], "output_pressure" = output_info["external"])
	else
		data["output_info"] = null

	data["input_flow_setting"] = round(input_flow_setting, 0.1)
	data["max_pressure"] = 10*ONE_ATMOSPHERE
	data["max_flowrate"] = ATMOS_DEFAULT_VOLUME_PUMP + 500

	return data

/obj/machinery/computer/general_air_control/supermatter_core/receive_signal(datum/signal/signal)
	if(!signal || signal.encryption) return

	var/id_tag = signal.data["tag"]

	if(input_tag == id_tag)
		set_input_info(signal.data)
	else if(output_tag == id_tag)
		set_output_info(signal.data)
	else
		..(signal)

/obj/machinery/computer/general_air_control/supermatter_core/proc/ui_act_adj_pressure(datum/act/op/A, adj_pressure as num) as num
	if(isnull(adj_pressure))
		return FALSE
	set_pressure_setting(adj_pressure)
	return TRUE

/obj/machinery/computer/general_air_control/supermatter_core/proc/ui_act_adj_input_flow_rate(datum/act/op/A, adj_input_flow_rate as num) as num
	if(isnull(adj_input_flow_rate))
		return FALSE
	set_input_flow_setting(adj_input_flow_rate) //default flow rate limit for air injectors
	return TRUE

/// The injector / vent commands: one radio signal each (the op's key says which).
/obj/machinery/computer/general_air_control/supermatter_core/proc/ui_act_tank_command(datum/act/op/A) as num
	if(!radio_connection())
		return FALSE
	var/datum/signal/signal = new
	signal.transmission_method = TRANSMISSION_RADIO //radio signal
	rel_set(signal, nameof(/datum/signal::source), src)
	switch(A.key)
		if("in_refresh_status")
			set_input_info(null)
			signal.data = list ("tag" = input_tag, "status" = 1)
		if("in_toggle_injector")
			set_input_info(null)
			signal.data = list ("tag" = input_tag, "power_toggle" = 1)
		if("in_set_flowrate")
			set_input_info(null)
			signal.data = list ("tag" = input_tag, "set_volume_rate" = "[input_flow_setting]")
		if("out_refresh_status")
			set_output_info(null)
			signal.data = list ("tag" = output_tag, "status" = 1)
		if("out_toggle_power")
			set_output_info(null)
			signal.data = list ("tag" = output_tag, "power_toggle" = 1)
		if("out_set_pressure")
			set_output_info(null)
			signal.data = list ("tag" = output_tag, "set_external_pressure" = "[pressure_setting]", "checks" = 1)
	signal.data["sigtype"]="command"
	radio_connection().post_signal(src, signal, radio_filter = RADIO_ATMOSIA)
	return TRUE


/obj/machinery/computer/general_air_control/supermatter_core/outlet_choice_made(datum/act/op/A)
	var/datum/prompt/choice/air_control_port/R = A.step_answer("port")
	var/mob/user = A.actor
	var/obj/item/multitool/tool = R.tool
	switch(R.value)
		if ("Set")
			if (!istype(tool.connectable(), /obj/machinery/atmospherics/unary/vent_pump))
				to_chat(user, span_warning("Error: Buffer is either empty, or object in buffer is invalid. Device should be Air Vent"))
				return

			var/obj/machinery/atmospherics/unary/vent_pump/pump = tool.connectable()
			output_tag = pump.id_tag
			pump.set_external_pressure_bound(0)
			pump.external_pressure_bound_default = 0
			to_chat(user, span_notice("You have set the outlet!"))
			return

		if ("Clear")
			output_tag = null
			to_chat(user, span_notice("You have cleared the outlet!"))
			return

/obj/machinery/computer/general_air_control/supermatter_core/inlet_choice_made(datum/act/op/A)
	var/datum/prompt/choice/air_control_port/R = A.step_answer("port")
	var/mob/user = A.actor
	var/obj/item/multitool/tool = R.tool
	switch(R.value)
		if ("Set")
			to_chat(user, span_notice("The buffer is [tool.connectable()]"))
			if (!istype(tool.connectable(), /obj/machinery/atmospherics/unary/outlet_injector))
				to_chat(user, span_warning("Error: Buffer is either empty, or object in buffer is invalid. Device should be Injector"))
				return

			var/obj/machinery/atmospherics/unary/outlet_injector/injector = tool.connectable()
			input_tag = injector.id
			to_chat(user, span_notice("You have set the inlet!"))
			return

		if ("Clear")
			input_tag = null
			to_chat(user, span_notice("You have cleared the inlet!"))
			return

/obj/machinery/computer/general_air_control/fuel_injection
	icon = 'icons/obj/computer.dmi'
	icon_screen = "alert:0"
	var/device_tag //: text|null
	var/list/device_info //: list(text = json)
	var/cutoff_temperature = 2000 as num
	var/on_temperature = 1200 as num

/// Automation: each step re-reads the latest sensor broadcasts and commands the injectors.
/obj/machinery/computer/general_air_control/fuel_injection/var/automation = 0 as num

/// While its automation is on, every machine service interval; without a radio the work stops until automation is switched again.
/obj/machinery/computer/general_air_control/fuel_injection/proc/work_step(datum/act/timer/A) as num
	if(!radio_connection())
		return PROCESS_KILL
	if(automation)

		var/injecting = 0
		for(var/id_tag in sensor_information)
			var/list/data = LAZYACCESS(sensor_information, id_tag)
			if(data["temperature"])
				if(data["temperature"] >= cutoff_temperature)
					injecting = 0
					break
				if(data["temperature"] <= on_temperature)
					injecting = 1

		var/datum/signal/signal = new
		signal.transmission_method = TRANSMISSION_RADIO //radio signal
		rel_set(signal, nameof(signal.source), src)

		signal.data = list(
			"tag" = device_tag,
			"power" = injecting,
			"sigtype"="command"
		)

		radio_connection().post_signal(src, signal, radio_filter = RADIO_ATMOSIA)

CAPABILITIES(/obj/machinery/computer/general_air_control/fuel_injection)
	started_work(step = PROC_REF(work_step), starts = TRUE, when = nameof(automation), wakes_on = list(nameof(automation)))
	op("refresh_status", ui_act("refresh_status"), then(PROC_REF(ui_act_refresh_status)))
	op("toggle_automation", ui_act("toggle_automation"), then(PROC_REF(ui_act_toggle_automation)))
	op("toggle_injector", ui_act("toggle_injector"), then(PROC_REF(ui_act_toggle_injector)))
	op("injection", ui_act("injection"), then(PROC_REF(ui_act_injection)))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/air_management/injector_control))

/obj/machinery/computer/general_air_control/fuel_injection/ui_data(datum/act/eval/A)
	var/list/data = ..()
	data["automation"] = automation
	data["fuel"] = 1

	if(device_info)
		data["device_info"] = list("power" = device_info["power"], "volume_rate" = device_info["volume_rate"])
	else
		data["device_info"] = null

	return data

/obj/machinery/computer/general_air_control/fuel_injection/receive_signal(datum/signal/signal)
	if(!signal || signal.encryption) return

	var/id_tag = signal.data["tag"]

	if(device_tag == id_tag)
		set_device_info(signal.data)
	else
		..(signal)

/obj/machinery/computer/general_air_control/fuel_injection/proc/ui_act_refresh_status(datum/act/op/A) as num
	set_device_info(null)
	if(!radio_connection())
		return FALSE

	var/datum/signal/signal = new
	signal.transmission_method = TRANSMISSION_RADIO //radio signal
	rel_set(signal, nameof(/datum/signal::source), src)
	signal.data = list(
		"tag" = device_tag,
		"status" = 1,
		"sigtype"="command"
	)
	radio_connection().post_signal(src, signal, radio_filter = RADIO_ATMOSIA)
	. = TRUE

/obj/machinery/computer/general_air_control/fuel_injection/proc/ui_act_toggle_automation(datum/act/op/A) as num
	set_automation(!automation)
	return OP_OK

/obj/machinery/computer/general_air_control/fuel_injection/proc/ui_act_toggle_injector(datum/act/op/A) as num
	set_device_info(null)
	if(!radio_connection())
		return FALSE

	var/datum/signal/signal = new
	signal.transmission_method = TRANSMISSION_RADIO //radio signal
	rel_set(signal, nameof(/datum/signal::source), src)
	signal.data = list(
		"tag" = device_tag,
		"power_toggle" = 1,
		"sigtype"="command"
	)

	radio_connection().post_signal(src, signal, radio_filter = RADIO_ATMOSIA)
	. = TRUE

/obj/machinery/computer/general_air_control/fuel_injection/proc/ui_act_injection(datum/act/op/A) as num
	if(!radio_connection())
		return FALSE

	var/datum/signal/signal = new
	signal.transmission_method = TRANSMISSION_RADIO //radio signal
	rel_set(signal, nameof(/datum/signal::source), src)
	signal.data = list(
		"tag" = device_tag,
		"inject" = 1,
		"sigtype"="command"
	)

	radio_connection().post_signal(src, signal, radio_filter = RADIO_ATMOSIA)
	. = TRUE

#undef SENSOR_PRESSURE
#undef SENSOR_TEMPERATURE
#undef SENSOR_O2
#undef SENSOR_PHORON
#undef SENSOR_N2
#undef SENSOR_CO2
#undef SENSOR_N2O
#undef SENSOR_CH4

/// radio connection (a relation view: it reads null once the target is deleted).
/obj/machinery/air_sensor/proc/radio_connection() as /datum/radio_frequency
	return radio_connection

/// radio connection (a relation view: it reads null once the target is deleted).
/obj/machinery/computer/general_air_control/proc/radio_connection() as /datum/radio_frequency
	return radio_connection
