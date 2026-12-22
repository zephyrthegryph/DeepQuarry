/obj/machinery/computer/ship/sensors
	name = "sensors console"
	icon_keyboard = "teleport_key"
	icon_screen = "teleport"
	extra_view = 4
	var/tmp/obj/machinery/shipsensors/sensors

// fancy sprite
/obj/machinery/computer/ship/sensors/adv
	icon_keyboard = null
	icon_state = "adv_sensors"
	icon_screen = "adv_sensors_screen"

CAPABILITIES(/obj/machinery/computer/ship/sensors/adv)
	configure(light_glow(color = "#05A6A8"))

/obj/machinery/computer/ship/sensors/attempt_hook_up(obj/effect/overmap/visitable/ship/sector)
	if(!(. = ..()))
		return
	find_sensors()

/obj/machinery/computer/ship/sensors/proc/find_sensors() as null
	if(!linked())
		return
	for(var/obj/machinery/shipsensors/S in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(linked().check_ownership(S))
			rel_set(src, nameof(sensors), S)
			refresh_sensor_light()
			break

/obj/machinery/computer/ship/sensors/proc/refresh_sensor_light() as null
	if(!linked())
		return
	if(sensors() && sensors().use_power && sensors().powered())
		var/sensor_range = round(sensors().range * 1.5) + 1
		set_glow(linked(), GLOW(sensor_range + 0.5, null, null))
	else
		set_glow(linked(), GLOW(0, null, null))

// The sensors window: one op per button; the range is asked in the op (asks()), and applied by its handler.
CAPABILITIES(/obj/machinery/computer/ship/sensors)
	configure(light_glow(color = "#77fff8"))
	started_work(step = PROC_REF(work_step), starts = PROC_REF(step_start_condition))
	interface("OvermapShipSensors")
	ui_shape(viewing = bool(), on = bool(), range = nullable(num()), health = num(), max_health = num(), heat = num(), critical_heat = num(), status = schema_text(), contacts = list_of(row(name = schema_text(), ref = int(), bearing = num())))
	without("ui_open")
	op("viewing", ui_act("viewing"), then(PROC_REF(ui_act_viewing)))
	op("link", ui_act("link"), then(PROC_REF(ui_act_link)))
	op("scan", ui_act("scan", arg("scan", schema_ref(/obj/effect/overmap))), then(PROC_REF(ui_act_scan)))
	op("range", ui_act("range"),
		asks(/datum/prompt/number/ship_sensor_range, fields = list("default" = computed(PROC_REF(sensor_range_default)), "displayed_max" = computed(PROC_REF(sensor_range_max))), step = "range"),
		then(PROC_REF(ui_act_range)))
	op("toggle_sensor", ui_act("toggle_sensor"), then(PROC_REF(ui_act_toggle_sensor)))
	ref_one(nameof(sensors))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/sensors)))

/obj/machinery/computer/ship/sensors/ui_prepare(mob/user, datum/tgui/ui)
	if(!linked())
		display_reconnect_dialog(user, "sensors")
		return FALSE

	return TRUE

/obj/machinery/computer/ship/sensors/ui_title(mob/user)
	return "[linked().name] Sensors Control"

/// The window data.
/obj/machinery/computer/ship/sensors/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()

	data["viewing"] = !!viewing_overmap(user)
	data["on"] = 0
	data["range"] = null
	data["health"] = 0
	data["max_health"] = 0
	data["heat"] = 0
	data["critical_heat"] = 0
	data["status"] = "MISSING"
	data["contacts"] = list()

	if(sensors())
		data["on"] = !!sensors().use_power
		data["range"] = sensors().range
		data["health"] = sensors().get_integrity()
		data["max_health"] = sensors().max_integrity
		data["heat"] = sensors().heat
		data["critical_heat"] = sensors().critical_heat
		if(sensors().get_integrity() <= 0)
			data["status"] = "DESTROYED"
		else if(!sensors().powered())
			data["status"] = "NO POWER"
		else if(!sensors().in_vacuum())
			data["status"] = "VACUUM SEAL BROKEN"
		else
			data["status"] = "OK"
		var/list/contacts /*: list(list(text = null|num|text)) */ = list()
		for(var/obj/effect/overmap/O in exterior_range(7,linked()))
			if(linked() == O)
				continue
			if(!O.scannable)
				continue
			var/bearing = round(90 - ATAN2(O.x - linked().x, O.y - linked().y),5)
			if(bearing < 0)
				bearing += 360
			contacts.Add(list(list("name"=O.name, "ref"=handle_of(O), "bearing"=bearing)))
		data["contacts"] = contacts

	return data

/// The console's guard: it works a linked ship.
/obj/machinery/computer/ship/sensors/controls_refusal(datum/act/op/A)
	. = ..()
	if(.)
		return
	if(!linked())
		return /datum/msg/req_silent

/obj/machinery/computer/ship/sensors/proc/sensor_range_default(datum/act/op/A) as num
	return sensors()?.range

/obj/machinery/computer/ship/sensors/proc/sensor_range_max(datum/act/op/A) as num|text
	return world.view

/obj/machinery/computer/ship/sensors/proc/ui_act_viewing(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!(A.authority & AUTH_REMOTE_ACCESS)) // a silicon views over its link, from anywhere it can work the console
		if(exterior_dist(user, src) > 1 || user.blinded || !linked())
			. = FALSE
		else if(!viewing_overmap(user) && linked())
			start_coordinated_remoteview(src, user, linked(), viewers)
		else
			user.reset_perspective()
	terminal_typed(user)
	return TRUE

/obj/machinery/computer/ship/sensors/proc/ui_act_link(datum/act/op/A) as num
	find_sensors()
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/sensors/proc/ui_act_scan(datum/act/op/A, obj/effect/overmap/scan) as num
	if(istype(scan) && !QDELETED(scan) && (scan in exterior_seen(7,linked())))
		new/obj/item/paper/(get_turf(src), scan.get_scan_data(A.actor), "paper (Sensor Scan - [scan])")
		playsound(src, "sound/machines/printer.ogg", 30, 1)
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/sensors/proc/ui_act_range(datum/act/op/A) as num
	if(!sensors())
		return FALSE
	var/nrange = A.step_value("range")
	if(nrange)
		sensors().set_range(CLAMP(nrange, 1, world.view))
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/sensors/proc/ui_act_toggle_sensor(datum/act/op/A) as num
	if(!sensors())
		return FALSE
	sensors().toggle()
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/sensors/proc/work_step(datum/act/timer/A) as num
	refresh_sensor_light()
	return PROCESS_KILL

/obj/machinery/shipsensors
	// EMPs burn out the delicate sensor elements (20 integrity from a heavy pulse).
	name = "sensors suite"
	desc = "Long range gravity scanner with various other sensors, used to detect irregularities in surrounding space. Can only run in vacuum to protect delicate quantum BS elements."
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "sensors"
	anchored = TRUE
	max_integrity = 200
	var/critical_heat = 50 as num // sparks and takes damage when active & above this heat
	var/heat_reduction = 1.5 as num // mitigates this much heat per tick
	var/heat = 0 as num
	var/range = 1 as num

// sensor consoles lose it.
/obj/machinery/shipsensors/lifecycle_dematerialize()
	for(var/obj/machinery/computer/ship/sensors/console in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(!(console.sensors == src))
			continue
		rel_clear(console, nameof(console.sensors))
		console.refresh_sensor_light()
	return ..()

/obj/machinery/shipsensors/proc/refresh_linked_consoles() as null
	for(var/obj/machinery/computer/ship/sensors/console in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(console.sensors() == src)
			console.refresh_sensor_light()

/// The sensors are damaged.
/obj/machinery/shipsensors/proc/damaged(datum/act/A) as num
	return get_integrity_damage() > 0

/// The repair takes a fifth of a decisecond per point of damage, half a second at least.
/obj/machinery/shipsensors/proc/weld_time(datum/act/A) as num
	return max(5, get_integrity_damage() / 5)

/obj/machinery/shipsensors/proc/weld_repair_done(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You finish repairing the damage to [src]."))
	repair_damage(max_integrity - get_integrity())

/obj/machinery/shipsensors/proc/in_vacuum() as num
	var/turf/T=get_turf(src)
	if(istype(T))
		var/datum/gas_mixture/environment = T.return_air()
		if(environment && environment.return_pressure() > MINIMUM_PRESSURE_DIFFERENCE_TO_SUSPEND)
			return 0
	return 1

/// The look (the draw sweep: from its template).
/obj/machinery/shipsensors/draw(datum/look/look)
	..()
	look.state("[use_power ? "sensors" : "sensors_off"]")

/obj/machinery/shipsensors/examine(mob/user)
	. = ..()
	if(get_integrity() <= 0)
		. += span_danger("It is wrecked.")
	else if(get_integrity() < max_integrity * 0.25)
		. += span_danger("It looks like it's about to break!")
	else if(get_integrity() < max_integrity * 0.5)
		. += span_danger("It looks seriously damaged!")
	else if(get_integrity() < max_integrity * 0.75)
		. += "It shows signs of damage!"

/obj/machinery/shipsensors/proc/toggle() as null
	if(!use_power && (get_integrity() <= 0 || !in_vacuum()))
		return // No turning on if broken or misplaced.
	if(!use_power) //need some juice to kickstart
		use_power_oneoff(power_of(src).idle*5)
	set_use_power(!use_power)
	refresh_linked_consoles()
	work_start(src)

// Its periodic work: work_step() while it is started (code/library/machine/started_work.dm).
MSG_DEF_SELF(shipsensors/repairing, span_notice("You start repairing the damage to %T%."))

CAPABILITIES(/obj/machinery/shipsensors)
	configure(atom_rules(emp_integrity_factor = 0.2))
	configure(uses_power(idle = 5000))
	started_work(step = PROC_REF(work_step), starts = PROC_REF(step_start_condition))
	op("use_welder", lit_welder(fuel = 0), priority(OP_PRIORITY_DEFAULT), when_proc(PROC_REF(damaged)), begins(MSG(shipsensors/repairing)), plays(SFX_ITEMS_WELDER, at_start = TRUE), wait(PROC_REF(weld_time)), then(PROC_REF(weld_repair_done)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(sensors_emp_shutdown)))

/obj/machinery/shipsensors/proc/work_step(datum/act/timer/A) as num
	if(use_power) //can't run in non-vacuum
		if(!in_vacuum())
			toggle()
		if(heat > critical_heat)
			src.visible_message(span_danger("\The [src] violently spews out sparks!"), chat_type = MESSAGE_TYPE_WARNING)
			fx_sparks(src, 3)

			take_damage(rand(10,50), BURN, FIRE)
			toggle()
		set_heat(heat + (power_of(src).idle/15000))

	if (heat > 0)
		set_heat(max(0, heat - heat_reduction))
	if(!use_power && heat <= 0)
		return PROCESS_KILL

/obj/machinery/shipsensors/power_change()
	. = ..()
	if(use_power && !powered())
		toggle()

/obj/machinery/shipsensors/proc/set_range(nrange as num) as null
	range = nrange
	change_power_consumption(1500 * (range**2), USE_POWER_IDLE) //Exponential increase, also affects speed of overheating
	refresh_linked_consoles()


/// A pulse knocks running sensors offline.
/obj/machinery/shipsensors/proc/sensors_emp_shutdown(datum/act/A) as null
	if(!use_power)
		return
	toggle()

/obj/machinery/shipsensors/atom_destruction(damage_flag as num|text)
	. = ..()
	if(use_power)
		toggle()

/obj/machinery/shipsensors/weak
	heat_reduction = 0.2
	desc = "Miniaturized gravity scanner with various other sensors, used to detect irregularities in surrounding space. Can only run in vacuum to protect delicate quantum bluespace elements."

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/shipsensors/step_start_condition()
	return use_power

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/computer/ship/sensors/step_start_condition()
	return TRUE // its sensor light

/// Accessor for the sensors var.
/obj/machinery/computer/ship/sensors/proc/sensors() as /obj/machinery/shipsensors
	return sensors

/datum/prompt/number/ship_sensor_range
	question = "Set new sensors range"
	title = "Sensor range"
	timeout = 0
	var/displayed_max //: num|null

/datum/prompt/number/ship_sensor_range/present(mob/user)
	var/datum/tgui_input_number/prompt/box = new(user, question, title, default || 0, displayed_max, 0, timeout, FALSE, GLOB.tgui_always_state)
	rel_set(box, nameof(box.prompt), src)
	box.tgui_interact(user)
	return box
