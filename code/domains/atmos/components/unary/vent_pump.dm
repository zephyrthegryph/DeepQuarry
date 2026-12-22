// The vent pump: an area air device (code/domains/atmos/area_air_device.dm) the air alarm drives over the radio, whose flow law is a Rust device edge
// between its pipe and the turf it faces (device.rs Flow: a volume rate, the turf side bounded by the external check, the pipe side by the internal
// one). The flow's rate is its volume times fifty litres a second, as it has been since the flow law moved to Rust; power_rating is what it draws, not
// what limits it (a power-limited flow would change every station's ventilation rates).
//
// What it is: CAPABILITIES below. Its own code is the Rust push, its radio commands and status, the gauge and the look.

/obj/machinery/atmospherics/unary/vent_pump
	icon = 'icons/atmos/vent_pump.dmi'
	icon_state = "map_vent"
	pipe_state = "uvent"

	name = "Air Vent"
	desc = "Has a valve and pump attached to it"
	use_power = USE_POWER_OFF
	power_rating = 30000 // 7500 W ~ 10 HP // 30000 W

	connect_types = CONNECT_TYPE_REGULAR|CONNECT_TYPE_SUPPLY //connects to regular and supply pipes

	level = 1
	/// Its radio tag (area_air_device()): a map gives it, else it is made unique.
	var/id_tag = null as text|null
	var/frequency = PUMPS_FREQ as num

	/// 1 releasing into the room, 0 siphoning out of it.
	var/pump_direction = 1 as num

	// The bounds and the checks are the vent's Rust component's (get_/set_ over native_write()): there is no var for them.
	init_external_pressure_bound = ONE_ATMOSPHERE
	init_internal_pressure_bound = 0

	/// VENT_CHECK_EXTERNAL: never past external_pressure_bound in the room. VENT_CHECK_INTERNAL: never past internal_pressure_bound in the pipe.
	init_pressure_checks = VENT_CHECK_EXTERNAL

	// What a "default" radio command restores.
	var/external_pressure_bound_default = ONE_ATMOSPHERE as num
	var/internal_pressure_bound_default = 0 as num
	var/pressure_checks_default = VENT_CHECK_EXTERNAL as num

	/// The volume of its pipe-side air, L (a bigger vent moves more: its flow is fifty times this a second).
	var/vent_volume = ATMOS_DEFAULT_VOLUME_PUMP as num


CAPABILITIES(/obj/machinery/atmospherics/unary/vent_pump)
	pipe_device_port()
	configure(movable_motion(blocks_emissive = EMISSIVE_BLOCK_NONE))
	setup(PROC_REF(prepare_vent_renderer))
	configure(uses_power(idle = 150))
	area_air_device(AREA_AIR_VENT, status_proc = PROC_REF(status_fields), commands = list(
		"purge" = PROC_REF(cmd_purge),
		"stabalize" = PROC_REF(cmd_stabilize),
		"power" = PROC_REF(cmd_power),
		"power_toggle" = PROC_REF(cmd_power_toggle),
		"checks" = PROC_REF(cmd_checks),
		"checks_toggle" = PROC_REF(cmd_checks_toggle),
		"direction" = PROC_REF(cmd_direction),
		"set_internal_pressure" = PROC_REF(cmd_set_internal),
		"set_external_pressure" = PROC_REF(cmd_set_external),
		"adjust_internal_pressure" = PROC_REF(cmd_adjust_internal),
		"adjust_external_pressure" = PROC_REF(cmd_adjust_external),
		"reset_external_pressure" = PROC_REF(cmd_reset_external),
		"reset_internal_pressure" = PROC_REF(cmd_reset_internal)))
	weld_shut()
	multitool_settings(list(
		list("ID Tag", "id_tag", "text", 30),
		list("Frequency", "frequency", "frequency", null, "Note, [PUMPS_FREQ] will only hail Air Alarms for this device."),
		list("Direction", PROC_REF(flip_direction), "action"),
		list("-SAVE TO BUFFER-", PROC_REF(save_to_buffer), "action")))
	air_device_unwrench()
	examine_line(PROC_REF(gauge_text))
	on_change(WELD_SHUT_WELDED, ANY, then(PROC_REF(running_changed)))
	on_change(nameof(use_power), ANY, then(PROC_REF(running_changed)))

/obj/machinery/atmospherics/unary/vent_pump/on
	use_power = USE_POWER_IDLE
	icon_state = "map_vent_out"

/obj/machinery/atmospherics/unary/vent_pump/aux
	icon_state = "map_vent_aux"
	icon_connect_type = "-aux"
	connect_types = CONNECT_TYPE_AUX //connects to aux pipes

/obj/machinery/atmospherics/unary/vent_pump/siphon
	pump_direction = 0

/obj/machinery/atmospherics/unary/vent_pump/siphon/on
	use_power = USE_POWER_IDLE
	icon_state = "map_vent_in"

/obj/machinery/atmospherics/unary/vent_pump/siphon/on/atmos
	use_power = USE_POWER_IDLE
	icon_state = "map_vent_in"
	init_external_pressure_bound = 0
	external_pressure_bound_default = 0
	init_internal_pressure_bound = 2000
	internal_pressure_bound_default = 2000
	init_pressure_checks = VENT_CHECK_INTERNAL
	pressure_checks_default = VENT_CHECK_INTERNAL

/obj/machinery/atmospherics/unary/vent_pump/high_volume
	name = "Large Air Vent"
	power_rating = 45000 // 15 kW ~ 20 HP // 45000
	vent_volume = ATMOS_DEFAULT_VOLUME_PUMP + 800

CAPABILITIES(/obj/machinery/atmospherics/unary/vent_pump/high_volume)
	configure(uses_power(channel = EQUIP))

/// A shuttle chamber has no station distribution main. Its closed loop ships with
/// a finite reserve in each pump, spent and recovered through the normal flow law.
CAPABILITIES(/obj/machinery/atmospherics/unary/vent_pump/high_volume/shuttle)
	setup(PROC_REF(charge_reserve), mapload = TRUE)

/obj/machinery/atmospherics/unary/vent_pump/high_volume/shuttle/proc/charge_reserve(mapload as num) as null
	if(!mapload)
		return
	var/reserve = 10 * ONE_ATMOSPHERE * vent_volume / (T20C * R_IDEAL_GAS_EQUATION)
	air_contents.set_moles(GAS_O2, reserve * O2STANDARD)
	air_contents.set_moles(GAS_N2, reserve * N2STANDARD)

/obj/machinery/atmospherics/unary/vent_pump/high_volume/aux
	icon_state = "map_vent_aux"
	icon_connect_type = "-aux"
	connect_types = CONNECT_TYPE_AUX //connects to aux pipes

// Wall mounted vents
/obj/machinery/atmospherics/unary/vent_pump/high_volume/wall_mounted
	name = "Wall Mounted Air Vent"

/obj/machinery/atmospherics/unary/vent_pump/high_volume/wall_mounted/can_unwrench()
	return FALSE // No way to construct these, so don't let them be removed.

// Return the air from the turf in "front" of us (opposite the way the pipe is facing)
/obj/machinery/atmospherics/unary/vent_pump/high_volume/wall_mounted/return_air()
	var/turf/T = get_step(src, GLOB.reverse_dir[dir])
	if(isnull(T))
		return ..()
	return T.return_air()

/obj/machinery/atmospherics/unary/vent_pump/engine
	name = "Engine Core Vent"
	power_rating = 30000	//15 kW ~ 20 HP
	vent_volume = ATMOS_DEFAULT_VOLUME_PUMP + 500 //meant to match air injector

CAPABILITIES(/obj/machinery/atmospherics/unary/vent_pump/engine)
	configure(uses_power(channel = ENVIRON))

/obj/machinery/atmospherics/unary/vent_pump/proc/prepare_vent_renderer() as null
	air_contents.set_volume(vent_volume)
	set_icon(null)

/obj/machinery/atmospherics/unary/vent_pump/receive_signal(datum/signal/signal, receive_method as num, receive_param as num)
	area_air_receive(src, signal)

// ---- the Rust device edge ----

/// The vent's flow law is its own VentPump component (rust_bindings.md section 14; the law is device.rs's Flow). The turf is side A: releasing fills it
/// up to the external bound (the stop) and drains the pipe no lower than the internal bound (a cap); siphoning drains the room down to the external
/// bound and fills the pipe no higher than the internal bound. With only the internal check, it is the stop; with neither, the room fills without
/// bound or drains to nothing. What DM publishes is the device edge between its pipe and the turf it faces, and the inputs it owns: which way it
/// faces, its volume and whether it runs.
/obj/machinery/atmospherics/unary/vent_pump/push_to_rust()
	if(QDELETED(src))
		return
	rust_push_inputs()
	var/datum/gas_mixture/environment = node ? return_air() : null
	if(!environment)
		rust_unregister_device()
		return
	rust_set_turf_device(1, environment)

/// Pushes the inputs DM owns to the component: which way it faces, its volume, and whether it runs.
/obj/machinery/atmospherics/unary/vent_pump/rust_push_inputs()
	if(vg_entity)
		push_pump_direction(vent_pump_input_pump_direction())
		push_vent_volume(vent_pump_input_vent_volume())
	rust_push_running()

/obj/machinery/atmospherics/unary/vent_pump/rust_device_binds_self()
	return TRUE

/obj/machinery/atmospherics/unary/vent_pump/vent_pump_input_pump_direction()
	return pump_direction

/obj/machinery/atmospherics/unary/vent_pump/vent_pump_input_vent_volume()
	return vent_volume

/// It moves gas: powered, on, not welded, and piped.
/obj/machinery/atmospherics/unary/vent_pump/vent_pump_input_running()
	return !!(can_pump() && node)

/obj/machinery/atmospherics/unary/vent_pump/rust_push_running()
	if(vg_entity)
		push_running(vent_pump_input_running())

/// The settings have no DM var, so each has one hand setter over the one write door. Rust clamps; the stored value is returned.
/obj/machinery/atmospherics/unary/vent_pump/proc/set_external_pressure_bound(value as num) as num
	return native_write(src, NATIVE_VENTPUMP_EXTERNAL_PRESSURE_BOUND, value)

/obj/machinery/atmospherics/unary/vent_pump/proc/set_internal_pressure_bound(value as num) as num
	return native_write(src, NATIVE_VENTPUMP_INTERNAL_PRESSURE_BOUND, value)

/obj/machinery/atmospherics/unary/vent_pump/proc/set_pressure_checks(value as num) as num
	return native_write(src, NATIVE_VENTPUMP_PRESSURE_CHECKS, value)

/obj/machinery/atmospherics/unary/vent_pump/rust_device_stepped(moles as num, power_w as num, target_reached as num)
	atmos_note_flow_rate(src, abs(moles))

/// The edge and the inputs are pushed (once per frame) when the pipe or the direction change.
/obj/machinery/atmospherics/unary/vent_pump/derived()
	. = ..()
	. += rust_push(nameof(node), nameof(pump_direction))
	. += drawn_from(nameof(use_power), nameof(pump_direction), nameof(node))

/// It moves gas: powered, on, not welded.
/obj/machinery/atmospherics/unary/vent_pump/proc/can_pump() as num
	return operable() && use_power && !weld_shut_welded(src, null)

// ---- the look ----

/obj/machinery/atmospherics/unary/vent_pump/draw(datum/look/look)
	..()
	var/turf/T = get_turf(src)
	if(!istype(T))
		return
	var/vent_icon = "vent"
	if(!T.is_plating() && node && node.level == 1 && istype(node, /obj/machinery/atmospherics/pipe))
		vent_icon += "h"
	if(weld_shut_welded(src, null))
		vent_icon += "weld"
	else if(!use_power || !node || !operable())
		vent_icon += "off"
	else
		vent_icon += "[pump_direction ? "out" : "in"]"
	look.overlay(GLOB.icon_manager.get_atmos_icon("device", , , vent_icon))

/// The pump starts or stops (the power, the weld): it is heard.
/obj/machinery/atmospherics/unary/vent_pump/proc/running_changed(datum/act/A) as null
	rust_push_running()
	var/static/start_sound = SFX_MACHINES_AIR_PUMP_AIRPUMPSTART
	var/static/stop_sound = SFX_MACHINES_AIR_PUMP_AIRPUMPSHUTDOWN
	playsound(src, can_pump() ? start_sound : stop_sound, 25, ignore_walls = FALSE, volume_channel = VOLUME_CHANNEL_MACHINERY_IDLE)

/obj/machinery/atmospherics/unary/vent_pump/update_underlays()
	..()
	underlays.Cut()
	var/turf/T = get_turf(src)
	if(!istype(T))
		return
	if(!T.is_plating() && node && node.level == 1 && istype(node, /obj/machinery/atmospherics/pipe))
		return
	if(node)
		add_underlay(T, node, dir, node.icon_connect_type)
	else
		add_underlay(T,, dir)

/obj/machinery/atmospherics/unary/vent_pump/hide()
	update_underlays()

/// The gauge, to someone beside it.
/obj/machinery/atmospherics/unary/vent_pump/proc/gauge_text(datum/act/eval/A) as text
	var/mob/viewer = A.actor
	if(viewer && Adjacent(viewer))
		return "A small gauge in the corner reads [round(last_flow_rate, 0.1)] L/s; [round(last_power_draw)] W"
	return "You are too far away to read the gauge."

// ---- radio ----

/// What the vent reports beside the common status fields.
/obj/machinery/atmospherics/unary/vent_pump/proc/status_fields() as /list /*returns: list(text = null|num|text)*/
	return list(
		"direction" = pump_direction ? "release" : "siphon",
		"checks" = get_pressure_checks(),
		"internal" = get_internal_pressure_bound(),
		"external" = get_external_pressure_bound(),
		"power_draw" = last_power_draw,
		"flow_rate" = last_flow_rate)


/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_purge(value as num|text) as null
	set_pressure_checks(get_pressure_checks() & ~VENT_CHECK_EXTERNAL)
	set_pump_direction(0)

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_stabilize(value as num|text) as null
	set_pressure_checks(get_pressure_checks() | VENT_CHECK_EXTERNAL)
	set_pump_direction(1)

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_power(value as num|text) as null
	set_use_power(text2num("[value]"))

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_power_toggle(value as num|text) as null
	set_use_power(!use_power)

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_checks(value as num|text) as null
	set_pressure_checks(value == "default" ? pressure_checks_default : text2num("[value]"))

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_checks_toggle(value as num|text) as null
	set_pressure_checks(get_pressure_checks() ? 0 : (VENT_CHECK_EXTERNAL | VENT_CHECK_INTERNAL))

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_direction(value as num|text) as null
	set_pump_direction(text2num("[value]"))

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_set_internal(value as num|text) as null
	set_internal_pressure_bound(value == "default" ? internal_pressure_bound_default : clamp(text2num("[value]"), 0, ONE_ATMOSPHERE * 50))

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_set_external(value as num|text) as null
	set_external_pressure_bound(value == "default" ? external_pressure_bound_default : clamp(text2num("[value]"), 0, ONE_ATMOSPHERE * 50))

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_adjust_internal(value as num|text) as null
	set_internal_pressure_bound(clamp(get_internal_pressure_bound() + text2num("[value]"), 0, ONE_ATMOSPHERE * 50))

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_adjust_external(value as num|text) as null
	set_external_pressure_bound(clamp(get_external_pressure_bound() + text2num("[value]"), 0, ONE_ATMOSPHERE * 50))

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_reset_external(value as num|text) as null
	set_external_pressure_bound(ONE_ATMOSPHERE)

/obj/machinery/atmospherics/unary/vent_pump/proc/cmd_reset_internal(value as num|text) as null
	set_internal_pressure_bound(0)

// ---- the multitool ----

/// The multitool's "Direction": it flips between releasing and siphoning.
/obj/machinery/atmospherics/unary/vent_pump/proc/flip_direction(datum/act/op/A) as null
	set_pump_direction(!pump_direction)
	to_chat(A.actor, span_notice("[src] is now [pump_direction ? "pumping in" : "siphoning out"]."))

/// The multitool's "-SAVE TO BUFFER-": the vent goes into the multitool's buffer (for linking).
/obj/machinery/atmospherics/unary/vent_pump/proc/save_to_buffer(datum/act/op/A) as null
	var/obj/held_object = A.held
	if(istype(held_object, /obj/item/multitool))
		var/obj/item/multitool/tool = held_object
		rel_set(tool, nameof(tool.connectable), src)
