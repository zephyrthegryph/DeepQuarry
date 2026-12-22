//Amazing disperser from Bxil(tm). Some icons, sounds, and some code shamelessly stolen from ParadiseSS13.

/obj/machinery/computer/ship/disperser
	name = "obstruction removal ballista control"
	icon = 'icons/obj/computer.dmi'
	icon_state = "computer"

	icon_keyboard = "rd_key"
	icon_screen = "teleport"

	var/tmp/obj/machinery/disperser/front/front
	var/tmp/obj/machinery/disperser/middle/middle
	var/tmp/obj/machinery/disperser/back/back
	var/const/link_range = 16 //How far can the above stuff be maximum before we start complaining

	var/overmapdir = 0 as num

	var/caldigit = 4 as num //number of digits that needs calibration
	var/list/calibration /* what it is */ //: list(null|num)
	var/list/calexpected /* what is should be */ //: list(num)

	var/range = 1 as num //range of the explosion
	var/strength = 1 as num //strength of the explosion
	var/next_shot = 0 as num //round time where the next shot can start from
	var/const/coolinterval = 2 MINUTES //time to wait between safe shots in deciseconds

/obj/machinery/computer/ship/disperser/proc/prepare_disperser_parts() as null
	link_parts()
	reset_calibration()

// releases its linked parts.
/obj/machinery/computer/ship/disperser/on_destroy(force as num)
	release_links()
	..()

/obj/machinery/computer/ship/disperser/proc/link_parts() as num
	if(is_valid_setup())
		return TRUE

	for(var/obj/machinery/disperser/front/F in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(exterior_dist(src, F) >= link_range)
			continue
		var/backwards = turn(F.dir, 180)
		var/obj/machinery/disperser/middle/M = locate_within(get_step(F, backwards), /obj/machinery/disperser/middle)
		if(!M || exterior_dist(src, M) >= link_range)
			continue
		var/obj/machinery/disperser/back/B = locate_within(get_step(M, backwards), /obj/machinery/disperser/back)
		if(!B || exterior_dist(src, B) >= link_range)
			continue
		rel_set(src, nameof(front), F)
		rel_set(src, nameof(middle), M)
		rel_set(src, nameof(back), B)
		// The parts are relation views: one that is destroyed reads null, so is_valid_setup() fails
		// without a destruction signal on each.
		if(is_valid_setup())
			return TRUE
	return FALSE

/obj/machinery/computer/ship/disperser/proc/is_valid_setup() as num
	if(front() && middle() && back())
		var/everything_in_range = (exterior_dist(src, front()) < link_range) && (exterior_dist(src, middle()) < link_range) && (exterior_dist(src, back()) < link_range)
		var/everything_in_order = (middle().Adjacent(front()) && middle().Adjacent(back())) && (front().dir == middle().dir && middle().dir == back().dir)
		return everything_in_order && everything_in_range
	return FALSE

/obj/machinery/computer/ship/disperser/proc/release_links() as null
	rel_clear(src, nameof(front))
	rel_clear(src, nameof(middle))
	rel_clear(src, nameof(back))

/obj/machinery/computer/ship/disperser/proc/get_calibration() as /list /*returns: list(num)*/
	var/list/calresult[caldigit]
	for(var/i = 1 to caldigit)
		if(calibration[i] == calexpected[i])
			calresult[i] = 2
		else if(calibration[i] in calexpected)
			calresult[i] = 1
		else
			calresult[i] = 0
	return calresult

/obj/machinery/computer/ship/disperser/proc/reset_calibration() as null
	set_calexpected(new /list(caldigit))
	set_calibration(new /list(caldigit))
	for(var/i = 1 to caldigit)
		set_calexpected_at(i, rand(0,9))
		set_calibration_at(i, 0)

/obj/machinery/computer/ship/disperser/proc/cal_accuracy() as num
	var/top = 0
	var/divisor = caldigit * 2 //maximum possible value, aka 100% accuracy
	for(var/i in get_calibration())
		top += i
	return round(top * 100 / divisor)

/obj/machinery/computer/ship/disperser/proc/get_next_shot_seconds() as num
	return max(0, (next_shot - world.time) / 10)

/obj/machinery/computer/ship/disperser/proc/cool_failchance() as num
	return get_next_shot_seconds() * 1000 / coolinterval

/obj/machinery/computer/ship/disperser/proc/get_charge_type() as num
	var/obj/structure/ship_munition/disperser_charge/B = locate_within(get_turf(back()), /obj/structure/ship_munition/disperser_charge)
	if(B)
		return B.chargetype
	return OVERMAP_WEAKNESS_NONE

/obj/machinery/computer/ship/disperser/proc/get_charge() as /obj/structure/ship_munition/disperser_charge
	var/obj/structure/ship_munition/disperser_charge/B = locate_within(get_turf(back()), /obj/structure/ship_munition/disperser_charge)
	if(B)
		return B

// The disperser window: one op per button; a setting's number is asked in its op (asks()) and applied by the handler.
CAPABILITIES(/obj/machinery/computer/ship/disperser)
	setup(PROC_REF(prepare_disperser_parts))
	interface("OvermapDisperser")
	ui_shape(faillink = bool(), calibration = nullable(list_of(int())), overmapdir = nullable(int()), cal_accuracy = num(), strength = int(), range = int(), next_shot = int(), nopower = bool(), chargeload = nullable(schema_text()))
	without("ui_open")
	op("choose", ui_act("choose", arg("dir", num())), then(PROC_REF(ui_act_choose)))
	op("calibration", ui_act("calibration", arg("calibration", num())), asks(/datum/prompt/number/disperser_setting/calibration, step = "value"), then(PROC_REF(ui_act_calibration)))
	op("skill_calibration", ui_act("skill_calibration"), then(PROC_REF(ui_act_skill_calibration)))
	op("strength", ui_act("strength"), asks(/datum/prompt/number/disperser_setting/strength, step = "value"), then(PROC_REF(ui_act_strength)))
	op("range", ui_act("range"), asks(/datum/prompt/number/disperser_setting/range, step = "value"), then(PROC_REF(ui_act_range)))
	// the window's Fire ORB button sends "fire" (BURN is the damage type "burn", which no button sends)
	op(BURN, ui_act("fire"), then(PROC_REF(ui_act_burn)))
	ref_one(nameof(back))
	ref_one(nameof(front))
	ref_one(nameof(middle))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/disperser)))

/obj/machinery/computer/ship/disperser/ui_prepare(mob/user, datum/tgui/ui)
	if(!linked())
		display_reconnect_dialog(user, "disperser synchronization")
		return FALSE

	return TRUE

/obj/machinery/computer/ship/disperser/ui_title(mob/user)
	return "[linked().name] ORB control"

/// The window data.
/obj/machinery/computer/ship/disperser/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(null|num)|null|num|text) */ = list()
	data["faillink"] = FALSE
	data["calibration"] = null
	data["overmapdir"] = null
	data["cal_accuracy"] = 0
	data["strength"] = 0
	data["range"] = 0
	data["next_shot"] = -1
	data["nopower"] = TRUE
	data["chargeload"] = null

	if(!link_parts())
		data["faillink"] = TRUE
	else
		data["calibration"] = calibration
		data["overmapdir"] = overmapdir
		data["cal_accuracy"] = cal_accuracy()
		data["strength"] = strength
		data["range"] = range
		data["next_shot"] = round(get_next_shot_seconds())
		data["nopower"] = !data["faillink"] && (!front().powered() || !middle().powered() || !back().powered())

		var/charge = "UNKNOWN ERROR"
		if(get_charge_type() == OVERMAP_WEAKNESS_NONE)
			charge = "ERROR: No valid charge detected."
		else
			var/obj/structure/ship_munition/disperser_charge/B = get_charge()
			charge = B.chargedesc
		data["chargeload"] = charge

	return data

/// The console's guard: it works a linked ship.
/obj/machinery/computer/ship/disperser/controls_refusal(datum/act/op/A)
	. = ..()
	if(.)
		return
	if(!linked())
		return /datum/msg/req_silent

/obj/machinery/computer/ship/disperser/proc/ui_act_choose(datum/act/op/A, dir as num) as num
	set_overmapdir(sanitize_integer(dir, 0, 9, 0))
	reset_calibration()
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/disperser/proc/ui_act_calibration(datum/act/op/A, calibration_index as num|text) as num
	var/calnum = sanitize_integer(calibration_index, 0, caldigit)
	set_calibration_at(calnum + 1, sanitize_integer(A.step_value("value"), 0, 9, 0))
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/disperser/proc/ui_act_skill_calibration(datum/act/op/A) as num
	for(var/i = 1 to 2)
		set_calibration_at(i, calexpected[i])
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/disperser/proc/ui_act_strength(datum/act/op/A) as num
	var/value = A.step_value("value")
	if(value)
		set_strength(sanitize_integer(value, 1, 5, 1))
		middle().update_idle_power_usage(strength * range * 100)
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/disperser/proc/ui_act_range(datum/act/op/A) as num
	var/value = A.step_value("value")
	if(value)
		set_range(sanitize_integer(value, 1, 5, 1))
		middle().update_idle_power_usage(strength * range * 100)
	terminal_typed(A.actor)
	return TRUE

/obj/machinery/computer/ship/disperser/proc/ui_act_burn(datum/act/op/A) as num
	fire(A.actor)
	terminal_typed(A.actor)
	return TRUE

/// Accessor for the middle var.
/obj/machinery/computer/ship/disperser/proc/middle() as /obj/machinery/disperser/middle
	return middle

/// Accessor for the back var.
/obj/machinery/computer/ship/disperser/proc/back() as /obj/machinery/disperser/back
	return back

/// Accessor for the front var.
/obj/machinery/computer/ship/disperser/proc/front() as /obj/machinery/disperser/front
	return front

/datum/prompt/number/disperser_setting
	timeout = 0
	var/display_min = 0 as num
	var/display_max = 9 as num

/datum/prompt/number/disperser_setting/normalize(given as num)
	return isnum(given) ? given : null

/datum/prompt/number/disperser_setting/present(mob/user)
	var/datum/tgui_input_number/prompt/box = new(user, question, title, default, display_max, display_min, timeout, TRUE, GLOB.tgui_always_state)
	rel_set(box, nameof(box.prompt), src)
	box.tgui_interact(user)
	return box

/datum/prompt/number/disperser_setting/calibration
	question = "0-9"
	title = "disperser calibration"
	default = 0

/datum/prompt/number/disperser_setting/strength
	question = "1-5"
	title = "disperser strength"
	default = 1
	display_min = 1
	display_max = 5

/datum/prompt/number/disperser_setting/range
	question = "1-5"
	title = "disperser radius"
	default = 1
	display_min = 1
	display_max = 5
