// The lighting system
//
// consists of light fixtures (/obj/machinery/light) and light tube/bulb items (/obj/item/light)

// status values shared between lighting fixtures and items
#define LIGHT_BULB_TEMPERATURE 400 //K - used value for a 60W bulb
#define LIGHT_EMERGENCY_POWER_USE 0.2 //How much power emergency lights will consume per tick

DECLARE_SHARED_CACHE(light_type_instance, GLOBAL_PROC_REF(build_light_type_instance), SC_NEVER) //: list(path = /obj/item/light)

/proc/build_light_type_instance(light_type /*: path /obj/item/light */) as /obj/item/light
	return new light_type

/proc/get_light_type_instance(light_type /*: path */) as /obj/item/light
	return CACHED(light_type_instance, light_type)

// the standard tube light fixture
//
// The fixture is declared (doc/rewrite/final_api.html section 16, doc/rewrite/conversion_guide.md): ONE CAPABILITIES list says what it is: a machine
// on the area's light channel, the bulb in its socket and the emergency cell it holds, the area it stands in, the ops that put a bulb in, take one
// out, smash, open and tune it, the night shift and emergency switches it reads from its area, the timers of its cell and its flicker. The
// imperative parts below are its own: the light arithmetic of refresh_light(), the emergency discharge accounting, the conditions and effects the
// list names and its look.
//
// What the machine core keeps until the machine track (phase 4): the NOPOWER bit, power_change() (the area calls it on every channel change and
// on every use of a light switch: the fixture reads has_power() then), `on`, set_use_power() and the update of the area's power tally.

STAT(/obj/machinery/light, nightshift_enabled, ANY)
STAT(/obj/machinery/light, area_emergency_off, ANY)

MSG_DEF_SELF(light/fitted, "There is a bulb in it already.")
MSG_DEF_SELF(light/wrong_kind, "This type of light requires another kind.")

/obj/machinery/light
	name = "light fixture"
	icon = 'icons/obj/lighting.dmi'
	var/base_state = "tube" as text		// base description and icon_state
	icon_state = "tube1"
	desc = "A lighting fixture."
	anchored = TRUE
	plane = MOB_PLANE
	layer = BELOW_MOB_LAYER
	use_power = USE_POWER_ACTIVE
	max_integrity = 20
	/// What light is currently in the socket. Use bulb() to read it: a stock bulb is made the first time it is read.
	var/obj/item/light/installed_light
	/// A stock light_type bulb held as data (containment.md section 5, "created on first use"): its status, switchcount and rigged are the fixture's own.
	/// bulb() makes it real, the first time something takes it, swaps it or needs the item.
	var/stock_bulb = FALSE as num
	/// The charge of a stock emergency cell held as data, or null for none: emergency_cell() makes it real, the first time its charge is used.
	var/stock_cell_charge as num|null
	on = 0					// 1 if on, 0 if off
	var/brightness_range as num|null
	var/brightness_power as num|null
	var/brightness_color as text|null
	/// LIGHT_OK, _EMPTY, _BURNED or _BROKEN.
	var/status = LIGHT_OK as num
	/// flicker(): flicks still to go, the flicker colour, and the colours to restore at the end.
	var/tmp/flicks_left = 0 as num
	var/tmp/flicker_color as text|null
	var/tmp/flicker_original_color as text|null
	var/tmp/flicker_original_color_ns as text|null
	var/light_type = /obj/item/light/tube /* the type of light item */ //: path|null
	var/construct_type = /obj/machinery/light_construct //: path|null
	/// How many times it was switched on: the odds of the bulb burning out.
	var/switchcount = 0 as num
	var/rigged = 0 as num				// true if rigged to explode
	var/needsound = FALSE as num		// Flag to prevent playing turn-on sound multiple times, and from playing at roundstart
	var/shows_alerts = TRUE as num		// Flag for if this fixture should show alerts.  Make sure icon states exist!
	var/current_alert = null as text|null	// Which alert are we showing right now?
	var/auto_flicker = FALSE as num // If true, will constantly flicker, so long as someone is around to see it (otherwise its a waste of CPU).
	var/obj/item/cell/emergency_light/cell
	/// World time the emergency discharge was last settled (0 for none).
	var/emergency_discharge_started = 0 as num
	var/start_with_cell = TRUE as num	// if true, this fixture generates a very weak cell at roundstart
	var/emergency_mode = FALSE as num	// if true, the light is in emergency mode
	var/no_emergency = FALSE as num	// if true, this light cannot ever have an emergency mode
	var/bulb_emergency_brightness_mul = 0.5 as num	// multiplier for this light's base brightness in emergency power mode
	var/bulb_emergency_colour = "#FF3232" as text	// determines the colour of the light while it's in emergency mode
	var/bulb_emergency_pow_mul = 1.5 as num	// the multiplier for determining the light's power in emergency mode
	var/bulb_emergency_pow_min = 1 as num	// the minimum value for the light's power in emergency mode
	var/nightshift_allowed = TRUE as num
	var/brightness_range_ns as num|null
	var/brightness_power_ns as num|null
	var/brightness_color_ns as text|null
	var/overlay_color = LIGHT_COLOR_INCANDESCENT_TUBE as text
	var/flickering = FALSE as num
	/// TRUE: the lit glow is drawn on the lighting-above plane, over every mob (an overhead lamp, which hangs above heads). FALSE: it is
	/// drawn with the fixture on its own plane and layer, so a mob in front of it covers it, with an emissive copy beneath that lets the glow through the dark.
	var/overlay_above_everything = FALSE as num
	/// The area's lights power state the fixture last acted on (so a channel change that changes nothing here does nothing). Null: a fixture
	/// the map load left unpowered, which has lost no power: its emergency cell stays off until power has reached it and gone again.
	var/tmp/last_area_power = null as num|null


CAPABILITIES(/obj/machinery/light)
	configure(atom_rules(integrity_failure = 0.5))
	on_notice(/datum/notice/machinery_broken, then(PROC_REF(light_broken)))
	configure(light_glow(range = 6, power = 1, color = "#E0EFF0")) // the starting tube's glow and draw (lighting_fixture_glow.dm says why)
	configure(uses_power(idle = 2, active = 12, channel = LIGHT))
	extend(/datum/act/hit/generic, instead(then(PROC_REF(smashed_by))))
	powered(POWER_CHANNEL_LIGHTING)
	owns_one(nameof(installed_light), /obj/item/light)
	owns_one(nameof(cell), /obj/item/cell/emergency_light)
	contributes(STAT_NIGHTSHIFT_ENABLED, PROC_REF(wants_nightshift))
	contributes(STAT_AREA_EMERGENCY_OFF, PROC_REF(emergency_switched_off))
	op("insert", item(/obj/item/light), label("Insert bulb"), wait(0),
		needs(req(PROC_REF(bulb_refusal))), then(PROC_REF(insert_held)))
	op("remove", hand(), when(req_empty_hand()), label("Remove bulb"), wait(0), then(PROC_REF(take_bulb)))
	op("hit", item(/obj/item), hostile(), when(req_on_origin(ORIGIN_CLICK | ORIGIN_MENU, req_stance(I_HURT))), wait(0), then(PROC_REF(hit_by)))
	op("toggle_emergency", remote(), label("Toggle emergency lights"), wait(0), then(PROC_REF(toggle_emergency_lights)))
	op("remote_flicker", remote(), gesture(GESTURE_ALT), when(req_actor_kind(/mob/living/silicon/ai)), label("Flicker"), wait(0),
		then(PROC_REF(remote_flicker)))
	op("open_casing", tool(TOOL_SCREWDRIVER), when_proc(PROC_REF(socket_empty)), wait(0), then(PROC_REF(open_casing)))
	op("tune", tool(TOOL_MULTITOOL), when_proc(PROC_REF(bulb_can_be_tuned)), light_tune_parts(TYPE_PROC_REF(/obj/machinery/light, tune_needs_number), TYPE_PROC_REF(/obj/machinery/light, tune_needs_color)), then(PROC_REF(tuned)))
	examine_line(PROC_REF(examine_status))
	examine_line(PROC_REF(examine_charge))
	on_change(nameof(status), ANY, then(PROC_REF(status_changed)))
	on_change(nameof(nightshift_enabled), ANY, then(PROC_REF(area_lighting_changed)))
	on_change(nameof(area_emergency_off), ANY, then(PROC_REF(area_lighting_changed)))
	every(PROC_REF(flicker_delay), then(PROC_REF(do_flicker)), when = nameof(flickering))
	every(2 SECONDS, then(PROC_REF(auto_flicker_check)), when_proc = PROC_REF(flicker_watching))
	param(nameof(construct_at_make), pos = 1, keep = FALSE, overrides = TRUE)
	setup(PROC_REF(start_up_fixture), mapload = TRUE)

/// The area's night shift reaches a fixture through its area (the area's stat is fed by its APC); a fixture that does not allow it ignores it.
/obj/machinery/light/proc/wants_nightshift(datum/act/A) as num
	return nightshift_allowed && power_area?.lights_nightshift

/// The area's APC switched emergency lighting off.
/obj/machinery/light/proc/emergency_switched_off(datum/act/A) as num
	return !!power_area?.lights_emergency_off

/// The area's night shift or emergency lighting changed: the fixture redraws its light.
/obj/machinery/light/proc/area_lighting_changed(datum/act/A) as null
	if(QDELETED(src))
		return
	refresh_light(FALSE)

/// A bulb that is not whole switches the fixture off (also for a status written by someone else, at the next drain).
/obj/machinery/light/proc/status_changed(datum/act/A) as null
	if(status != LIGHT_OK)
		set_on(FALSE)

/// The fixture's bulb state, and the light off at once when the bulb is not whole.
/obj/machinery/light/proc/set_bulb_status(value as num) as null
	set_status(value)
	if(status != LIGHT_OK)
		set_on(FALSE)

/obj/machinery/light/flicker
	auto_flicker = TRUE

/obj/machinery/light/no_nightshift
	nightshift_allowed = FALSE

// the smaller bulb light fixture

/obj/machinery/light/small
	icon_state = "bulb1"
	base_state = "bulb"
	desc = "A small lighting fixture."
	light_type = /obj/item/light/bulb
	construct_type = /obj/machinery/light_construct/small
	shows_alerts = FALSE
	overlay_color = LIGHT_COLOR_INCANDESCENT_BULB

/obj/machinery/light/small/flicker
	auto_flicker = TRUE

/obj/machinery/light/poi
	start_with_cell = FALSE

/obj/machinery/light/small/poi
	start_with_cell = FALSE

/obj/machinery/light/flamp
	icon = 'icons/obj/lighting.dmi'
	icon_state = "flamp1"
	base_state = "flamp"
	plane = OBJ_PLANE
	layer = OBJ_LAYER
	desc = "A floor lamp."
	light_type = /obj/item/light/bulb/large
	construct_type = /obj/machinery/light_construct/flamp
	shows_alerts = FALSE
	var/lamp_shade = 1 as num
	overlay_color = LIGHT_COLOR_INCANDESCENT_BULB


/obj/machinery/light/flamp/flicker
	auto_flicker = TRUE

/obj/machinery/light/small/emergency
	light_type = /obj/item/light/bulb/red
	nightshift_allowed = FALSE

/obj/machinery/light/small/emergency/flicker
	auto_flicker = TRUE

/obj/machinery/light/spot
	name = "spotlight"
	light_type = /obj/item/light/tube/large
	shows_alerts = FALSE

/obj/machinery/light/spot/no_nightshift
	nightshift_allowed = FALSE

/obj/machinery/light/spot/flicker
	auto_flicker = TRUE

/obj/machinery/light/flamp/noshade
	lamp_shade = 0

// ---- what it looks like ----

/// The fixture is lit by its emergency cell: off the grid and in emergency mode (refresh_light() ends the mode when the cell runs out). Its draw shows the lit
/// tube in the emergency colour then.
/obj/machinery/light/proc/emergency_lit() as num
	return !on && emergency_mode

/// The fixture's picture: the bulb's state, and the glow of a lit tube.
/obj/machinery/light/draw(datum/look/look)
	..()
	switch(status)
		if(LIGHT_OK)
			if(shows_alerts && current_alert && on)
				look.state("[base_state]-alert-[current_alert]")
				look.overlay(light_overlay(FALSE, "[base_state]-alert-[current_alert]"))
				look.overlay(light_emissive("[base_state]-alert-[current_alert]"), when = !overlay_above_everything)
			else
				look.state("[base_state][on]")
				if(on)
					look.overlay(light_overlay())
					look.overlay(light_emissive(), when = !overlay_above_everything)
				else if(emergency_lit())
					look.overlay(light_overlay(TRUE, null, null, bulb_emergency_colour))
					look.overlay(light_emissive(), when = !overlay_above_everything)
		if(LIGHT_EMPTY)
			look.state("[base_state]-empty")
		if(LIGHT_BURNED)
			look.state("[base_state]-burned")
		if(LIGHT_BROKEN)
			look.state("[base_state]-broken")

/// A floor lamp with a shade is drawn in its shade; without it, as any fixture.
/obj/machinery/light/flamp/draw(datum/look/look)
	if(!lamp_shade)
		return ..()
	switch(status)
		if(LIGHT_OK)
			look.state("flampshade[on]")
			if(on)
				look.overlay(light_overlay(TRUE, null, "flampshade"))
				look.overlay(light_emissive(null, "flampshade"), when = !overlay_above_everything)
			else if(emergency_lit())
				look.overlay(light_overlay(TRUE, null, "flampshade", bulb_emergency_colour))
				look.overlay(light_emissive(null, "flampshade"), when = !overlay_above_everything)
		if(LIGHT_EMPTY, LIGHT_BURNED, LIGHT_BROKEN)
			look.state("flampshade0")

/// The lit glow over the sprite, tinted by the light's colour. An overhead lamp draws it on the lighting-above plane; any other fixture draws it on
/// its own plane at its own layer, so a mob standing in front of the fixture (a large one reaching over it) covers it like the fixture.
/obj/machinery/light/proc/light_overlay(do_color = TRUE as num, provided_state = null as text, state_base = null as text, tint = null as text) as /image
	var/image/overlay_layer
	if(provided_state)
		overlay_layer = image(icon, "[provided_state]-overlay")
	else
		overlay_layer = image(icon, "[state_base || base_state]-overlay")
	overlay_layer.appearance_flags = RESET_COLOR|KEEP_APART
	if(do_color && (tint || overlay_color))
		overlay_layer.color = tint || overlay_color
	if(overlay_above_everything)
		overlay_layer.plane = PLANE_LIGHTING_ABOVE
	return overlay_layer

/// The glow's emissive copy, for a fixture whose glow shares its plane with the mobs: it lets the glow through the dark, and the emissive blocker of
/// a mob in front of the fixture stops it, as a mob's own glow is stopped by nothing under it.
/obj/machinery/light/proc/light_emissive(provided_state = null as text, state_base = null as text) as /mutable_appearance
	return emissive_appearance(icon, "[provided_state || state_base || base_state]-overlay")

/// Within two tiles the fixture says what is in it.
/obj/machinery/light/proc/examine_status(datum/act/op/A) as text
	var/fitting = get_fitting_name()
	switch(status)
		if(LIGHT_OK)
			return "It is turned [on ? "on" : "off"]."
		if(LIGHT_EMPTY)
			return "The [fitting] has been removed."
		if(LIGHT_BURNED)
			return "The [fitting] is burnt out."
		if(LIGHT_BROKEN)
			return "The [fitting] has been smashed."
	return null

/// What the emergency cell holds, counting the drain that has not been settled yet.
/obj/machinery/light/proc/examine_charge(datum/act/op/A) as text
	if(!has_cell())
		return null
	var/charge = cell ? cell.charge : stock_cell_charge
	var/maxcharge = cell ? cell.maxcharge : initial(/obj/item/cell/emergency_light::maxcharge)
	if(cell && emergency_discharge_started)
		charge = max(0, charge - LIGHT_EMERGENCY_POWER_USE * (max(0, TIME_NOW(CLOCK_WORLD) - emergency_discharge_started) / (2 SECONDS)))
	return "Its backup power charge meter reads [round((charge / maxcharge) * 100, 0.1)]%."

// ---- alerts ----

/obj/machinery/light/proc/set_alert_atmos() as null
	if(!shows_alerts)
		return
	set_current_alert("atmos")
	refresh_light(FALSE)

/obj/machinery/light/proc/set_alert_fire() as null
	if(!shows_alerts)
		return
	set_current_alert("fire")
	refresh_light(FALSE)

/obj/machinery/light/proc/reset_alert() as null
	if(!shows_alerts)
		return

	// An alert changes the emitted color only. Leave the bulb, its tuning
	// and the fixture's normal and night settings untouched.
	set_current_alert(null)
	refresh_light(FALSE)

/obj/machinery/light/proc/set_alert_engineering() as null
	if(!shows_alerts)
		return
	set_current_alert("eng")
	refresh_light(FALSE)

// ---- the light the fixture gives ----

/// Works out what the fixture gives now (its bulb, the night shift, an alert, its cell) and sets it. `trigger`: a change of light may burn the bulb
/// out or set off a rigged one (the callers that merely follow an area or a flicker pass FALSE).
/obj/machinery/light/proc/refresh_light(trigger = 1 as num) as null
	if(!on)
		needsound = TRUE // Play sound next time we turn on
	else if(needsound)
		play_sfx(src, SFX_EFFECTS_LIGHTON)
		needsound = FALSE // Don't play sound again until we've been turned off

	if(on)
		var/correct_range = nightshift_enabled ? brightness_range_ns : brightness_range
		var/correct_power = nightshift_enabled ? brightness_power_ns : brightness_power
		var/correct_color = nightshift_enabled ? brightness_color_ns : brightness_color
		var/correct_overlay = nightshift_enabled ? brightness_color_ns : brightness_color //Gives lights the correct overlay if NS is enabled.
		if(current_alert) //Oh no, we're on fire! Or the atmos is bad! Let's change the color
			correct_range = brightness_range
			correct_power = brightness_power
			switch(current_alert)
				if("fire")
					correct_color = "#FF3030"
				if("atmos")
					correct_color = "#6D6DFC"
				if("eng")
					correct_color = "#ff9900"
			correct_overlay = correct_color
		if(glow_of(src).range != correct_range || glow_of(src).power != correct_power || glow_of(src).color != correct_color || overlay_color != correct_overlay)
			if(trigger && !auto_flicker)
				switchcount++
			if(rigged)
				if(status == LIGHT_OK && trigger)

					log_admin("LOG: Rigged light explosion, last touched by [forensic_data?.get_lastprint()]")
					message_admins("LOG: Rigged light explosion, last touched by [forensic_data?.get_lastprint()]")

					explode()
			else if(trigger && prob(min(60, switchcount*switchcount*0.01)))
				if(status == LIGHT_OK && trigger)
					set_bulb_status(LIGHT_BURNED)
					set_on(0)
					set_glow(src, GLOW(0, null, null))
			else
				set_use_power(USE_POWER_ACTIVE)
				set_glow(src, GLOW(correct_range, correct_power, correct_color))
				set_overlay_color(correct_overlay)
		if(emergency_charge_short())
			schedule_emergency_recharge()
	else if(!isnull(last_area_power) && has_emergency_power(LIGHT_EMERGENCY_POWER_USE) && !turned_off()) // not on a fixture that never had power (start_up_fixture())
		set_use_power(USE_POWER_IDLE)
		set_emergency_mode(TRUE)
		begin_emergency_discharge()
	else
		set_use_power(USE_POWER_IDLE)
		set_emergency_mode(FALSE) // the cell is flat (or the fixture may not use it): no emergency sprite
		set_glow(src, GLOW(0, null, null))
	// The active draw counts only while the lamp is on (use_power ACTIVE); a dark or emergency lamp is idle and draws its idle power. It follows the
	// lamp's glow while on and is left alone otherwise: a write republishes the power trait and re-settles every power-gated stat of the fixture
	// (about 1.2 ms a fixture when an area's lights go dark together), and turning back on finds the same draw and writes nothing.
	if(on)
		update_active_power_usage((glow_of(src).range * glow_of(src).power) * LIGHTING_POWER_FACTOR)

/// A simple mob's (or a xeno's) generic hit on it, taken over (the hit/generic action): HOOK_DECLINE lets the default generic attack land.
/obj/machinery/light/proc/smashed_by(datum/act/hit/generic/A) as num
	var/mob/user = A.attacker
	var/damage = A.damage
	if(!damage)
		return OP_OK
	if(status == LIGHT_EMPTY||status == LIGHT_BROKEN)
		to_chat(user, "That object is useless to you.")
		return OP_OK
	if(!(status == LIGHT_OK||status == LIGHT_BURNED))
		return OP_OK
	act_message(user, null, others = span_danger("%U% smashes the light!"))
	user.do_attack_animation(src)
	deal_damage(DAMAGE_BLUNT, max_integrity * (1 - atom_rules_of(src).integrity_failure) + DAMAGE_PRECISION, source = user, attacker = user)
	return OP_OK

// attempt to set the light's on/off status
// will not switch on if broken/burned/empty
/obj/machinery/light/proc/seton(s as num) as null
	set_on((s && status == LIGHT_OK))
	refresh_light()

/obj/machinery/light/get_cell()
	return emergency_cell()

/// Whether a bulb is fitted, real or stock.
/obj/machinery/light/proc/has_bulb() /*returns: num|/obj/item/light*/
	return installed_light || stock_bulb

/// The fitted bulb, made real if it was the stock one. Null when empty.
/obj/machinery/light/proc/bulb() as /obj/item/light
	if(stock_bulb)
		stock_bulb = FALSE
		var/obj/item/light/made = new light_type(src)
		rel_set(src, nameof(installed_light), made)
		made.set_status(status)
		made.switchcount = switchcount
		made.rigged = rigged
	return installed_light

/// The socket lets its bulb go without anyone taking it (its glass went into a light replacer's shards).
/obj/machinery/light/proc/discard_bulb() as null
	stock_bulb = FALSE
	rel_clear(src, nameof(installed_light))

/// Whether an emergency cell is fitted, real or stock.
/obj/machinery/light/proc/has_cell() /*returns: num|/obj/item/cell/emergency_light*/
	return cell || !isnull(stock_cell_charge)

/// The emergency cell, made real if it was the stock one. Null when none.
/obj/machinery/light/proc/emergency_cell() as /obj/item/cell/emergency_light
	if(!isnull(stock_cell_charge))
		var/charge = stock_cell_charge
		stock_cell_charge = null
		rel_set(src, nameof(cell), new /obj/item/cell/emergency_light(src))
		cell.set_charge(charge)
	return cell

/// The fixture lets its own emergency cell go (a frame's cell takes its place): the stock charge, or the real cell.
/obj/machinery/light/proc/forget_stock_cell() as null
	stock_cell_charge = null
	if(cell)
		spent(cell)

/// The emergency cell holds less than it can (a real one, or a stock one that started flat in a naturally depowered area): it recharges on power.
/obj/machinery/light/proc/emergency_charge_short() as num
	if(cell)
		return cell.charge < cell.maxcharge
	return !isnull(stock_cell_charge) && stock_cell_charge < initial(/obj/item/cell/emergency_light::maxcharge)

/// The fixture's emergency cell, held as a stock charge until it is used: what /obj/item/cell/emergency_light's own setup would give here (no charge in a
/// naturally depowered area, drain_if_area_depowered()).
/obj/machinery/light/proc/declare_emergency_cell() as null
	var/area/A = get_area(src)
	stock_cell_charge = (!A?.lightswitch || !glow_of(A).power) ? 0 : initial(/obj/item/cell/emergency_light::charge)

/obj/machinery/light/proc/get_fitting_name() as text
	var/obj/item/light/L /*: path /obj/item/light */ = light_type
	return initial(L.name)

/obj/machinery/light/proc/update_from_bulb(obj/item/light/L) as null
	set_bulb_status(L.status)
	switchcount = L.switchcount
	rigged = L.rigged

	brightness_range = L.brightness_range
	brightness_power = L.brightness_power
	brightness_color = L.brightness_color
	set_overlay_color(L.brightness_color)

	brightness_range_ns = L.nightshift_range
	brightness_power_ns = L.nightshift_power
	brightness_color_ns = L.nightshift_color

// ---- the socket ----

/// Requirement: the fitting is empty and takes this kind of light.
/// Why the held light does not go in, or null.
/obj/machinery/light/proc/bulb_refusal(datum/act/op/A) /*returns: path*/
	if(status != LIGHT_EMPTY)
		return /datum/msg/light/fitted
	if(!istype(A.held, light_type))
		return /datum/msg/light/wrong_kind
	return null

/// The socket has no bulb in it.
/obj/machinery/light/proc/socket_empty(datum/act/A) as num
	return status == LIGHT_EMPTY

/// Puts bulb `L` in the socket, from wherever it is (`user`'s hand: told why when it can't let go).
/obj/machinery/light/proc/insert_bulb(obj/item/light/L, mob/user) as num
	if(user && L.loc == user && !user.unEquip(L, FALSE, src))
		return FALSE
	if(L.loc != src)
		L.forceMove(src)
	rel_set(src, nameof(installed_light), L)
	. = TRUE
	update_from_bulb(L)
	stock_bulb = FALSE

	set_on(powered() && !turned_off()) // Do not instantly turn on lights if the area lightswitch is off
	refresh_light()

	if(on && rigged)

		log_admin("LOG: Rigged light explosion, last touched by [forensic_data?.get_lastprint()]")
		message_admins("LOG: Rigged light explosion, last touched by [forensic_data?.get_lastprint()]")

		explode()

/obj/machinery/light/proc/remove_bulb() as null
	switchcount = 0
	rel_take(src, nameof(installed_light))
	stock_bulb = FALSE
	set_bulb_status(LIGHT_EMPTY)
	refresh_light()

/// The op's work: the held light goes in.
/obj/machinery/light/proc/insert_held(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!insert_bulb(A.held, user))
		return OP_REFUSED
	to_chat(user, "You insert [installed_light].")
	refresh_light() // Like other places, this is done later down the line but this is essential to updating the overlay when nightmode is involved.
	add_fingerprint(user)
	return OP_OK

/// Any other item: smash the light, or stick it into an empty socket.
/obj/machinery/light/proc/hit_by(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(status != LIGHT_BROKEN && status != LIGHT_EMPTY)
		if(prob(1+combat_of(W).force * 5))

			to_chat(user, "You hit the light, and it smashes!")
			for(var/mob/M in exterior_viewers(src))
				if(M == user)
					continue
				M.show_message("[user.name] smashed the light!", 3, "You hear a tinkle of breaking glass", 2)
			if(on && !(W.flags & NOCONDUCT))
				if (prob(12))
					electrocute_mob(user, get_area(src), src, 0.3)
			broken()

		else
			to_chat(user, "You hit the light!")

	// attempt to stick weapon into light socket
	else if(status == LIGHT_EMPTY)
		to_chat(user, "You stick \the [W] into the light socket!")
		if(has_power() && !(W.flags & NOCONDUCT))
			fx_sparks(src, 3)
			if (prob(75))
				electrocute_mob(user, get_area(src), src, 0.7 + rand() * 0.3)
	return OP_OK

/// A screwdriver opens an empty fixture into a wired frame of its kind, facing the way it did.
/obj/machinery/light/proc/open_casing(datum/act/op/A) as num
	var/mob/user = A.actor
	playsound(src, sounds_of(A.held).use, 75, TRUE)
	act_message(user, src, MSG_SELF("You open %T%'s casing."), MSG_OTHERS("[user.name] opens %T%'s casing."), MSG_BLIND("You hear a noise."))
	replace_with(src, construct_type, null, FALSE, null, src)
	return OP_OK

/// Old attack_hand: remove the tube/bulb; burns hands if not protected and the light is on. Telekinesis takes it at range.
/obj/machinery/light/proc/take_bulb(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)

	if(status == LIGHT_EMPTY)
		to_chat(user, "There is no [get_fitting_name()] in this light.")
		return OP_OK

	if(!user.Adjacent(src))
		return take_bulb_telekinetically(user)

	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		if(H.species.can_shred(H, FALSE, 10))
			user.setClickCooldown(user.get_attack_speed())
			for(var/mob/M in exterior_viewers(src))
				M.show_message(span_red("[user.name] smashed the light!"), 3, "You hear a tinkle of breaking glass", 2)
			broken()
			return OP_OK

	// a lit bulb is too hot to take out bare-handed (fire-insulated gloves, a heat-proof species, cold resistance or telekinesis do)
	if(on)
		var/prot = 0
		var/mob/living/carbon/human/H = user

		if(istype(H))
			if(H.species.heat_level_1 > LIGHT_BULB_TEMPERATURE)
				prot = 1
			else if(H.get_equipped_item(SLOT_ID_GLOVES))
				var/obj/item/clothing/gloves/G = H.get_equipped_item(SLOT_ID_GLOVES)
				if(protection_of(G).max_heat)
					if(protection_of(G).max_heat > LIGHT_BULB_TEMPERATURE)
						prot = 1
		else
			prot = 1

		if(prot > 0 || (user.has_mutation(COLD_RESISTANCE)))
			to_chat(user, "You remove the light [get_fitting_name()]")
		else if(user.has_mutation(TK))
			to_chat(user, "You telekinetically remove the light [get_fitting_name()].")
		else
			to_chat(user, "You try to remove the [get_fitting_name()], but it's too hot and you don't want to burn your hand.")
			return OP_OK // if burned, don't remove the light
	else
		to_chat(user, "You remove the light [get_fitting_name()].")

	//Let's actually put the real bulb in their hand.
	var/obj/item/light/B = bulb()
	B.set_status(status) //Update the bulb they're being given. If it's broken, the bulb should be as well!
	remove_bulb()
	user.put_in_active_hand(B)	//puts it in our active hand
	return OP_OK

/// Pull the bulb out at range into a telekinetic grab.
/obj/machinery/light/proc/take_bulb_telekinetically(mob/user) as num
	to_chat(user, "You telekinetically remove the light [get_fitting_name()].")
	var/obj/item/light/B = bulb()
	B.set_status(status)
	remove_bulb()
	B.forceMove(src.loc)
	var/obj/item/tk_grab/O = new(src)
	user.put_in_active_hand(O)
	rel_set(O, nameof(O.host), user)
	O.focus_object(B)
	return OP_OK

/// A silicon's touch (an AI's click through its cameras, a cyborg's): its emergency lighting goes off or on.
/obj/machinery/light/proc/toggle_emergency_lights(datum/act/op/A) as num
	no_emergency = !no_emergency
	to_chat(A.actor, span_notice("Emergency lights for this fixture have been [no_emergency ? "disabled" : "enabled"]."))
	refresh_light(FALSE)
	return OP_OK

// ---- the area's power ----

/// returns if the light has power /but/ is manually turned off
/// if a light is turned off, it won't activate emergency power
/obj/machinery/light/proc/turned_off() as num
	var/area/A = get_area(src)
	return !A.lightswitch && A.power_light || flickering

/// returns whether this light has power: true if area has power and lightswitch is on
/obj/machinery/light/proc/has_power() as num
	var/area/A = get_area(src)
	return !!A && A.lightswitch && (!A.requires_power || A.power_light)

/obj/machinery/light/flamp/has_power()
	var/area/A = get_area(src)
	if(lamp_shade)
		return !!A && (!A.requires_power || A.power_light)
	else
		return !!A && A.lightswitch && (!A.requires_power || A.power_light)

/// returns whether this light has emergency power
/// can also return if it has access to a certain amount of that power
/obj/machinery/light/proc/has_emergency_power(pwr as num) as num
	if(no_emergency || area_emergency_off || !has_cell())
		return FALSE
	var/charge = cell ? cell.charge : stock_cell_charge
	if(pwr ? charge >= pwr : charge)
		return status == LIGHT_OK

/// attempts to use power from the installed emergency cell, returns true if it does and false if it doesn't
/obj/machinery/light/proc/use_emergency_power(pwr = LIGHT_EMERGENCY_POWER_USE as num, drain_seconds = 0 as num) as num
	if(turned_off())
		return FALSE
	if(!has_emergency_power(pwr))
		return FALSE
	// A zero draw (the first emergency look) reads the stock charge as it is: the cell is made only when charge is really taken.
	if(pwr <= 0 && !cell)
		if(stock_cell_charge > 750)
			emergency_cell() // the overcharged cell's short below works on the real one
		else
			set_glow(src, GLOW(brightness_range * bulb_emergency_brightness_mul, emergency_level_for(stock_cell_charge, emergency_capacity()), bulb_emergency_colour))
			return TRUE
	var/obj/item/cell/C = emergency_cell()
	if(C.charge > 750) //it's meant to handle 120 W, ya doofus. Not Anymore!!
		visible_message(span_warning("[src] short-circuits from too powerful of a power cell!"))
		set_bulb_status(LIGHT_BURNED)
		if(installed_light)
			installed_light.set_status(status)
		return FALSE
	C.use(pwr, seconds = drain_seconds)
	set_glow(src, GLOW(brightness_range * bulb_emergency_brightness_mul, emergency_light_power(C), bulb_emergency_colour))
	return TRUE

/// The emergency output on cell `C`: the ballast holds the lamp at its emergency level until the cell is down to what the dimmed level needs
/// (bulb_emergency_pow_min of bulb_emergency_pow_mul), then at that dimmed level until the cell runs out. Two levels, not a ramp: every station
/// light that loses power at the same moment changes level at the same moment, and each level change is a lighting update of every fixture in the dark.
/obj/machinery/light/proc/emergency_light_power(obj/item/cell/C) as num
	return emergency_level_for(C?.charge, C?.maxcharge)

/// The emergency output for a cell holding `charge` of `maxcharge` (a real cell's numbers or the stock charge's).
/obj/machinery/light/proc/emergency_level_for(charge as num, maxcharge as num) as num
	if(!maxcharge || bulb_emergency_pow_mul <= bulb_emergency_pow_min)
		return bulb_emergency_pow_min
	return charge > emergency_dim_for(maxcharge) ? bulb_emergency_pow_mul : bulb_emergency_pow_min

/// The cell charge below which the emergency output drops to its dimmed level.
/obj/machinery/light/proc/emergency_dim_charge(obj/item/cell/C) as num
	return emergency_dim_for(C.maxcharge)

/obj/machinery/light/proc/emergency_dim_for(maxcharge as num) as num
	return bulb_emergency_pow_mul > 0 ? bulb_emergency_pow_min / bulb_emergency_pow_mul * maxcharge : 0

/// The emergency cell's charge and capacity, from the real cell or the stock charge (no cell is made).
/obj/machinery/light/proc/emergency_charge() as num
	return cell ? cell.charge : (stock_cell_charge || 0)

/obj/machinery/light/proc/emergency_capacity() as num
	return cell ? cell.maxcharge : initial(/obj/item/cell/emergency_light::maxcharge)

// ---- flicker ----

/obj/machinery/light/proc/flicker(amount = rand(10, 20) as num, flicker_color as text|null) as null
	if(flickering) return
	if(on && status == LIGHT_OK)
		flicks_left = amount
		src.flicker_color = flicker_color
		flicker_original_color = brightness_color
		flicker_original_color_ns = brightness_color_ns
		set_flickering(TRUE)
		do_flicker()

/// The delay before the next flick.
/obj/machinery/light/proc/flicker_delay(datum/act/A) as num
	return rand(5, 15)

/// One flick of a flicker run; the run ends when the flicks run out or the bulb is no longer whole.
/obj/machinery/light/proc/do_flicker(datum/act/A) as null
	if(!flickering)
		return
	if(status != LIGHT_OK)
		set_flickering(FALSE)
		return
	set_on(!on)
	if(flicker_color && brightness_color != flicker_color)
		brightness_color = flicker_color
		brightness_color_ns = flicker_color
		refresh_light(0) //Yes. This is done here and then immediately followed up with another refresh. Why does it need that? I have no clue. But a single one does not work.
	refresh_light(0)
	if(!on) // Only play when the light turns off.
		play_sfx(src, SFX_EFFECTS_LIGHT_FLICKER)
	if(flicks_left > 0)
		flicks_left--
		return
	//All this happens after our final flicker.
	set_on((status == LIGHT_OK))
	brightness_color = flicker_original_color
	brightness_color_ns = flicker_original_color_ns
	refresh_light(0)
	refresh_light(0)
	set_flickering(FALSE)

/// An auto-flicker fixture waits on its cell for someone to see it.
/obj/machinery/light/proc/flicker_watching(datum/act/A) as num
	return auto_flicker && emergency_mode

/// An auto-flicker light on its cell flickers only while a player is near (radius 12); it rechecks every 2 seconds.
/obj/machinery/light/proc/auto_flicker_check(datum/act/A) as null
	if(!auto_flicker || !has_cell() || has_power() || !emergency_mode)
		return
	if(flickering)
		return
	if(check_for_player_proximity(src, radius = 12, ignore_ghosts = FALSE, ignore_afk = TRUE))
		seton(TRUE) // Lights must be on to flicker.
		flicker(5)
	else
		seton(FALSE) // Otherwise keep it dark and spooky for when someone shows up.

/// The AI's alt-click: the light flickers once.
/obj/machinery/light/proc/remote_flicker(datum/act/op/A) as num
	flicker(1)
	return OP_OK

// ---- the area's power: the fixture follows its area through the machine core's power_change() ----

/// Every channel change of the area, and every use of a light switch, reaches the fixture here.
/obj/machinery/light/power_change()
	. = ..()
	area_power_changed()

/// The fixture moved to another area: it follows that area's night shift and emergency lighting, and its power.
/obj/machinery/light/area_changed(area/old_area, area/new_area)
	rel_set(src, nameof(power_area), new_area)
	return ..()

/// The area's power_change() ran: act only if this light's power actually changed.
/obj/machinery/light/proc/area_power_changed() as null
	var/powered_now = !!has_power()
	// A fixture the map load left unpowered (null, start_up_fixture()) has lost nothing: its first has_power reading, drained after the load,
	// says what it already knew. Only power arriving settles it; the emergency cell answers a loss after that.
	if(powered_now == last_area_power || (!powered_now && isnull(last_area_power)))
		return
	last_area_power = powered_now
	if(powered_now)
		if(after_pending(src, "discharge"))
			settle_emergency_discharge()
			cancel_after(src, "discharge")
			emergency_discharge_started = 0
		set_emergency_mode(FALSE)
	else
		cancel_after(src, "recharge")
	seton(powered_now)
	if(powered_now)
		schedule_emergency_recharge()

/// The fixture stands in another area now (a turf moved with its lights): it reads that one.
/obj/machinery/light/proc/refresh_area() as null
	rel_set(src, nameof(power_area), get_area(src))
	area_power_changed()

/obj/machinery/light/proc/begin_emergency_discharge() as null
	if(!emergency_mode || !has_cell() || after_pending(src, "discharge"))
		return
	// Set the initial emergency appearance immediately, then account for charge in one batch when the light next has to change
	// (emergency_discharge_wait()).
	use_emergency_power(0)
	STAMP(src, emergency_discharge_started, CLOCK_WORLD)
	after(src, emergency_discharge_wait(), PROC_REF(continue_emergency_discharge), key = "discharge", clock = CLOCK_WORLD)

/obj/machinery/light/proc/settle_emergency_discharge() as null
	if(!emergency_discharge_started || !has_cell())
		return
	var/elapsed = max(0, world.time - emergency_discharge_started)
	STAMP(src, emergency_discharge_started, CLOCK_WORLD)
	var/amount = LIGHT_EMERGENCY_POWER_USE * (elapsed / (2 SECONDS))
	if(amount > 0)
		// A sustained draw over `elapsed`, settled in one batch: the cell sees its rate, not one surge.
		use_emergency_power(min(amount, emergency_cell().charge), elapsed / (1 SECOND))

/// The discharge batch is due: settle it and arm the next one, or end the emergency light.
/obj/machinery/light/proc/continue_emergency_discharge(datum/act/A) as null
	if(QDELETED(src))
		return
	if(has_power() || !emergency_mode || !has_cell())
		emergency_discharge_started = 0
		refresh_light(FALSE)
		return
	settle_emergency_discharge()
	if(!has_emergency_power(LIGHT_EMERGENCY_POWER_USE))
		emergency_discharge_started = 0
		refresh_light(FALSE)
		return
	after(src, emergency_discharge_wait(), PROC_REF(continue_emergency_discharge), key = "discharge", clock = CLOCK_WORLD)

/// How long the emergency cell can discharge before the light must change: its output drops to the dimmed level (emergency_light_power()) or the
/// cell runs out. The drain is settled in one batch then: a fixture in an unpowered area wakes twice over its cell's half hour, not every few
/// seconds (each wake is a timer, a redraw and a lighting update, and a station has a thousand such fixtures that all lose power together).
/obj/machinery/light/proc/emergency_discharge_wait() as num
	var/maxcharge = has_cell() ? emergency_capacity() : 0
	if(!maxcharge)
		return 2 SECONDS
	var/charge = emergency_charge()
	// The charge at which it runs out, or drops to the dimmed level if that comes first.
	var/target = LIGHT_EMERGENCY_POWER_USE
	var/dim = emergency_dim_for(maxcharge)
	if(charge > dim && bulb_emergency_pow_mul > bulb_emergency_pow_min)
		target = max(target, dim)
	// LIGHT_EMERGENCY_POWER_USE every two seconds; one decisecond past the crossing, and never sooner than one drain step.
	return max((charge - target) / LIGHT_EMERGENCY_POWER_USE * (2 SECONDS) + 1, 2 SECONDS)

/obj/machinery/light/proc/schedule_emergency_recharge() as null
	if(!emergency_charge_short() || !has_power() || after_pending(src, "recharge"))
		return
	emergency_cell() // charging works the real cell
	// Charging is time based. Preserve the historical rate of 0.4 charge every two seconds while stable power is available.
	var/charge_steps = CEILING((cell.maxcharge - cell.charge) / (LIGHT_EMERGENCY_POWER_USE * 2), 1)
	after(src, charge_steps * (2 SECONDS), PROC_REF(finish_emergency_recharge), key = "recharge", clock = CLOCK_OWN)

/obj/machinery/light/proc/finish_emergency_recharge(datum/act/A) as null
	if(QDELETED(src) || !emergency_cell() || !has_power())
		return
	cell.give(cell.maxcharge - cell.charge)
	refresh_light(FALSE)

// ---- heat, breaking, mending ----

/// Heat behaviour rule: the tube breaks above 450 C.
/obj/machinery/light/proc/rule_break_light(datum/rule/rule) as null
	broken()

// explode the light

/obj/machinery/light/proc/explode() as null
	broken()	// break it first to give a warning
	after(src, 0.2 SECONDS, PROC_REF(explode_now))

/obj/machinery/light/proc/explode_now(datum/act/A) as null
	if(QDELETED(src))
		return
	explosion(get_turf(src), 0, 0, 2, 2)
	expire(1)

/// break the light and make sparks if was on
/obj/machinery/light/proc/broken(skip_sound_and_sparks = FALSE as num) as null
	if(status == LIGHT_EMPTY)
		return

	if(!skip_sound_and_sparks)
		if(status == LIGHT_OK || status == LIGHT_BURNED)
			play_sfx(src, SFX_EFFECTS_GLASSHIT)
		if(on)
			fx_sparks(src, 3)
	set_bulb_status(LIGHT_BROKEN)
	if(installed_light) // the bulb takes the fixture's status
		installed_light.set_status(status)
	refresh_light()

/obj/machinery/light/proc/light_broken(datum/act/A) as null
	broken()

/obj/machinery/light/atom_fix()
	. = ..()
	fix()

/obj/machinery/light/proc/fix() as null
	if(status == LIGHT_OK)
		return
	set_bulb_status(LIGHT_OK)
	if(installed_light)
		installed_light.set_status(LIGHT_OK)
	set_on(1)
	refresh_light()

/// A power surge blows the light.
/obj/machinery/light/proc/surge_break() as null
	set_on(1)
	broken()

// the light item
// can be tube or bulb subtypes
// will fit into empty /obj/machinery/light of the corresponding type

/obj/item/light
	icon = 'icons/obj/lighting.dmi'
	w_class = ITEMSIZE_TINY
	MATERIAL_BULK(MAT_STEEL, 60)

	///LIGHT_OK, LIGHT_BURNED or LIGHT_BROKEN
	var/status = LIGHT_OK as num
	///Base icon_state name to append suffixes for status
	var/base_state as text|null
	///Number of times switched on/off
	var/switchcount = 0 as num
	///Is this light set to explode
	var/rigged = 0 as num
	///The chance (prob()) that this light will be broken at roundstart
	var/broken_chance = 2 as num

	///The raidus in turfs this light will reach. It will be at it's most dim this many turfs away.
	/// This is also used in power draw calculation for machinery/lights.
	var/brightness_range = 8 as num
	///The light will fall off over more/less range based on this. The formula is complicated.
	var/brightness_power = 1 as num
	///The color of the light emitted.
	var/brightness_color = LIGHT_COLOR_INCANDESCENT_TUBE as text

	///Replaces brightness_range during nightshifts.
	var/nightshift_range = 8 as num
	///Replaces brightness_power during nightshifts.
	var/nightshift_power = 0.45 as num
	///Replaces brightness_color during nightshifts.
	var/nightshift_color = LIGHT_COLOR_NIGHTSHIFT as text


	var/init_brightness_range = 8 as num
	var/init_brightness_power = 1 as num
	var/init_nightshift_range = 8 as num
	var/init_nightshift_power = 0.45 as num

/obj/item/light/tube
	name = "light tube"
	desc = "A replacement light tube."
	icon_state = "ltube"
	base_state = "ltube"
	item_state = "c_tube"
	MATERIAL_BULK(MAT_GLASS, 100)
	init_brightness_range = 7
	init_brightness_power = 2

/obj/item/light/tube/large
	w_class = ITEMSIZE_SMALL
	name = "large light tube"
	icon_state = "ltube_large"
	base_state = "ltube_large"

	init_brightness_range = 15
	init_brightness_power = 4
	init_nightshift_range = 10
	init_nightshift_power = 1.5

/obj/item/light/bulb
	name = "light bulb"
	desc = "A replacement light bulb."
	icon_state = "lbulb"
	base_state = "lbulb"
	item_state = "contvapour"
	MATERIAL_BULK(MAT_GLASS, 100)
	brightness_color = LIGHT_COLOR_INCANDESCENT_BULB

	init_brightness_range = 5
	init_brightness_power = 1
	init_nightshift_range = 3
	init_nightshift_power = 0.5

// For 'floor lamps' in outdoor use and such
/obj/item/light/bulb/large
	name = "large light bulb"
	icon_state = "lbulb_large"
	base_state = "lbulb_large"

	init_brightness_range = 7
	init_brightness_power = 1.5
	init_nightshift_range = 4
	init_nightshift_power = 0.75

/obj/item/light/throw_impact(atom/hit_atom)
	..()
	shatter()

/obj/item/light/bulb/red
	brightness_range = 4
	color = "#da0205"
	brightness_color = "#da0205"
	init_brightness_range = 4

/obj/item/light/bulb/blue
	brightness_range = 4
	color = "#028bda"
	brightness_color = "#028bda"
	init_brightness_range = 4


CAPABILITIES(/obj/item/light)
	configure(item_thrown(force = 5))
	configure(item_combat(force = 2))
	configure(item_sounds(drop = SFX_ITEMS_DROP_GLASS, pickup = SFX_ITEMS_PICKUP_GLASS))
	op("tune", tool(TOOL_MULTITOOL), light_tune_parts(TYPE_PROC_REF(/obj/item/light, tune_needs_number), TYPE_PROC_REF(/obj/item/light, tune_needs_color)), then(PROC_REF(tuned)))
	op("rig", item(/obj/item/reagent_containers/syringe), wait(0), then(PROC_REF(rigged_by_syringe)))
	op("shatter", at_target(), hostile(), when(not(req(/obj/machinery/light, of = ON_TARGET))), wait(0), then(PROC_REF(shatter_on_hit)))
	on_change(nameof(status), ANY, then(PROC_REF(status_changed)))
	param(nameof(fixture_at_make), pos = 1, keep = FALSE)
	setup(PROC_REF(take_fixture_state))

/// The picture of a light shows its state.
/obj/item/light/draw(datum/look/look)
	..()
	switch(status)
		if(LIGHT_OK)
			look.state(base_state)
		if(LIGHT_BURNED)
			look.state("[base_state]-burned")
		if(LIGHT_BROKEN)
			look.state("[base_state]-broken")

/// The description follows the state.
/obj/item/light/proc/status_changed(datum/act/A) as null
	switch(status)
		if(LIGHT_OK)
			desc = "A replacement [name]."
		if(LIGHT_BURNED)
			desc = "A burnt-out [name]."
		if(LIGHT_BROKEN)
			desc = "A broken [name]."

/// The fixture the bulb was taken from (its constructor param, dropped after init).
/obj/item/light/var/tmp/obj/machinery/light/fixture_at_make

/// A bulb taken out of a fixture keeps its state, rigging and brightness.
/obj/item/light/proc/take_fixture_state() as null
	var/obj/machinery/light/fixture = fixture_at_make
	if(fixture)
		set_status(fixture.status)
		rigged = fixture.rigged
		switchcount = fixture.switchcount
		fixture.transfer_fingerprints_to(src)

		//shouldn't be necessary to copy these unless someone varedits stuff, but just in case
		brightness_range = fixture.brightness_range
		brightness_power = fixture.brightness_power
		brightness_color = fixture.brightness_color

// ---- tuning a light with a multitool ----
//
// A multitool asks what to change, then asks for the new number or colour. The second question depends on the first answer, so each kind of
// answer is a prompt of its own that fills itself from the first (prepare()) and is asked only for its choice (asks(when =)).

#define LIGHT_TUNE_RANGE "Normal Range"
#define LIGHT_TUNE_POWER "Normal Brightness"
#define LIGHT_TUNE_COLOR "Normal Color"
#define LIGHT_TUNE_NIGHT_RANGE "Nightshift Range"
#define LIGHT_TUNE_NIGHT_POWER "Nightshift Brightness"
#define LIGHT_TUNE_NIGHT_COLOR "Nightshift Color"

/// What the multitool does to a light (the bulb's own, or the fixture's, the same list): the choice, then the value it needs.
/proc/light_tune_parts(needs_number as text, needs_color as text) as /list /*returns: list(/datum/entry/part|null)*/
	return list(
		wait(0),
		asks(/datum/prompt/choice, fields = list("question" = "What do you wish to change about this light?", "title" = "Light Adjustment", "choices" = list(LIGHT_TUNE_RANGE, LIGHT_TUNE_POWER, LIGHT_TUNE_COLOR, LIGHT_TUNE_NIGHT_RANGE, LIGHT_TUNE_NIGHT_POWER, LIGHT_TUNE_NIGHT_COLOR)), step = "what"),
		asks(/datum/prompt/number/light_tune, step = "number", when = needs_number),
		asks(/datum/prompt/color/light_tune, step = "color", when = needs_color))

/// The multitool's second question for a number: the bounds and the start follow what was chosen.
/datum/prompt/number/light_tune
	title = "Light Adjustment"

/datum/prompt/number/light_tune/prepare(datum/act/A)
	var/datum/act/op/O = A
	var/obj/item/light/B = light_tuned_bulb_of(O)
	var/datum/prompt/choice = O?.step_answer("what")
	if(!B || !choice)
		return
	switch(choice.value)
		if(LIGHT_TUNE_RANGE)
			question = "Choose the new range of the light! (1-[B.init_brightness_range])"
			default = B.init_brightness_range
			min_value = 1
			max_value = B.init_brightness_range
			step = 1
		if(LIGHT_TUNE_POWER)
			question = "Choose the new brightness of the light! (0.01 - [B.init_brightness_power])"
			default = B.init_brightness_power
			min_value = 0.01
			max_value = B.init_brightness_power
		if(LIGHT_TUNE_NIGHT_RANGE)
			question = "Choose the new range of the light! (1-[B.init_nightshift_range])"
			default = B.init_nightshift_range
			min_value = 1
			max_value = B.init_nightshift_range
			step = 1
		if(LIGHT_TUNE_NIGHT_POWER)
			question = "Choose the new brightness of the light! (0.01 - [B.init_nightshift_power])"
			default = B.init_nightshift_power
			min_value = 0.01
			max_value = B.init_nightshift_power

/// The multitool's second question for a colour.
/datum/prompt/color/light_tune
	question = "Choose a color to set the light to!"
	title = "Light Adjustment"

/datum/prompt/color/light_tune/prepare(datum/act/A)
	var/datum/act/op/O = A
	var/obj/item/light/B = light_tuned_bulb_of(O)
	var/datum/prompt/choice = O?.step_answer("what")
	if(!B || !choice)
		return
	default = (choice.value == LIGHT_TUNE_NIGHT_COLOR) ? B.nightshift_color : B.brightness_color

/// The bulb the op's holder is, or the bulb in the fixture it is.
/proc/light_tuned_bulb_of(datum/act/op/O) as /obj/item/light
	return light_tuned_bulb(O?.holder) // ALLOW(check_grep): the op's holder is the entity it runs on, never an admin holder

/// The bulb a multitool works on: the holder itself, or the bulb in a fixture.
/proc/light_tuned_bulb(datum/holder) as /obj/item/light
	if(istype(holder, /obj/item/light))
		var/obj/item/light/B = holder
		return B
	var/obj/machinery/light/L = holder
	return istype(L) ? L.bulb() : null

/// The first answer is one of the number choices.
/obj/item/light/proc/tune_needs_number(datum/act/op/A) as num
	var/datum/prompt/choice = A.step_answer("what")
	return choice && (choice.value in list(LIGHT_TUNE_RANGE, LIGHT_TUNE_POWER, LIGHT_TUNE_NIGHT_RANGE, LIGHT_TUNE_NIGHT_POWER))

/obj/item/light/proc/tune_needs_color(datum/act/op/A) as num
	var/datum/prompt/choice = A.step_answer("what")
	return choice && (choice.value in list(LIGHT_TUNE_COLOR, LIGHT_TUNE_NIGHT_COLOR))

/// Applies the answers to this bulb; a bulb in a fixture tells the fixture.
/obj/item/light/proc/apply_tune(datum/act/op/A) as num
	var/datum/prompt/choice = A.step_answer("what")
	var/datum/prompt/value = A.step_answer("number") || A.step_answer("color")
	if(!choice || !value || isnull(value.value))
		return OP_REFUSED
	switch(choice.value)
		if(LIGHT_TUNE_RANGE)
			brightness_range = num_or_null(value.value)
		if(LIGHT_TUNE_POWER)
			brightness_power = num_or_null(value.value)
		if(LIGHT_TUNE_COLOR)
			brightness_color = text_or_null(value.value)
		if(LIGHT_TUNE_NIGHT_RANGE)
			nightshift_range = num_or_null(value.value)
		if(LIGHT_TUNE_NIGHT_POWER)
			nightshift_power = num_or_null(value.value)
		if(LIGHT_TUNE_NIGHT_COLOR)
			nightshift_color = text_or_null(value.value)
	if(istype(loc, /obj/machinery/light))
		var/obj/machinery/light/fixture = loc
		fixture.update_from_bulb(src)
		fixture.refresh_light()
		fixture.refresh_light() //Yes it has to double update...Don't ask me why. I think it's stupid.
	return OP_OK

/obj/item/light/proc/tuned(datum/act/op/A) as num
	return apply_tune(A)

/// A syringe emptied into a light: phoron rigs it to explode.
/obj/item/light/proc/rigged_by_syringe(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/reagent_containers/syringe/S = A.held

	to_chat(user, "You inject the solution into the [src].")

	if(S.reagents.has_reagent(REAGENT_ID_PHORON, 5))

		log_admin("LOG: [user.name] ([user.ckey]) injected a light with phoron, rigging it to explode.")
		message_admins("LOG: [user.name] ([user.ckey]) injected a light with phoron, rigging it to explode.")

		rigged = 1

	S.reagents.clear_reagents()
	return OP_OK

/// A light used to hit anything but a fixture shatters (it was an attempt to put it in a socket otherwise).
/obj/item/light/proc/shatter_on_hit(datum/act/op/A) as num
	shatter()
	return OP_OK

/obj/item/light/proc/shatter() as null
	if(status == LIGHT_OK || status == LIGHT_BURNED)
		src.visible_message(span_red("[name] shatters."),span_red("You hear a small glass object shatter."))
		set_status(LIGHT_BROKEN)
		set_force(5)
		set_sharp(TRUE)
		play_sfx(src, SFX_EFFECTS_GLASSHIT)

//Lamp Shade
/obj/item/lampshade
	name = "lamp shade"
	desc = "A lamp shade for a lamp."
	icon = 'icons/obj/lighting.dmi'
	icon_state = "lampshade"
	w_class = ITEMSIZE_TINY

#undef LIGHT_BULB_TEMPERATURE
#undef LIGHT_EMERGENCY_POWER_USE

// I hate the way macros look stupid standing near lights. I don't care how absurd this looks.

/obj/machinery/light
	layer = BELOW_MOB_LAYER

// ition, to override the New() proc further below, since this is a lamp.
/// A floor lamp built from a frame starts without a cell or shade; a mapped one may get an emergency cell.
/obj/machinery/light/flamp/proc/start_up_lamp() as null
	if(construct_at_make)
		start_with_cell = FALSE
		set_lamp_shade(0)
	else
		if(start_with_cell && !no_emergency)
			declare_emergency_cell()

/// The frame the light is built from (its constructor param, dropped after init).
/obj/machinery/light/var/tmp/obj/machinery/light_construct/construct_at_make

// create a new lighting fixture
/// A light built from a frame starts empty and faces the frame's way; a mapped one is made with its bulb, and every light powers up.
/obj/machinery/light/proc/start_up_fixture(mapload as num) as null
	if(start_with_cell && !no_emergency)
		declare_emergency_cell()
	var/obj/machinery/light_construct/construct = construct_at_make
	if(construct)
		start_with_cell = FALSE
		set_bulb_status(LIGHT_EMPTY)
		construct_type = construct.type
		construct.transfer_fingerprints_to(src)
		set_dir(construct.dir)
	else
		stock_bulb = TRUE // the bulb is data until something needs the item (bulb())
		var/obj/item/light/L = get_light_type_instance(light_type) // the type's bulb, for its numbers
		update_from_bulb(L)
		if(prob(L.broken_chance))
			broken(1)

	set_on(powered()) // its power_area is the machine core's (machine_power_start())
	// Map load: a fixture with no power at load has lost none. It stays dark and keeps its cell (null: no power seen yet) until power reaches
	// it; the emergency cell starts on a loss after that (area_power_changed(): an APC failing, a cut, the area's after-load settle taking
	// the power an APC-less area started with). A fixture built later in a dark room has lost its power to its builder: it lights from its cell.
	last_area_power = (mapload && !on) ? null : !!has_power()
	refresh_light(0)

// Wall tube lights
/obj/item/light/tube
	brightness_range = 6
	brightness_power = 1

	nightshift_range = 6
	nightshift_power = 0.45

// Big tubes, unused I think
/obj/item/light/tube/large
	brightness_range = 8
	brightness_power = 2

	nightshift_range = 8
	nightshift_power = 1

// Small wall lights
/obj/item/light/bulb
	brightness_range = 4
	brightness_power = 1

	nightshift_range = 4
	nightshift_power = 0.45

// Floor lamps
/obj/item/light/bulb/large
	brightness_range = 6
	brightness_power = 1

	nightshift_range = 6
	nightshift_power = 0.45

// Floor tube lights

/obj/machinery/light/floortube
	icon_state = "floortube1"
	base_state = "floortube"
	desc = "A tube light set into a floor fixture."
	shows_alerts = FALSE
	plane = TURF_PLANE
	layer = ABOVE_TURF_LAYER
	construct_type = /obj/machinery/light_construct/floortube

/obj/machinery/light/floortube/flicker
	auto_flicker = TRUE

// Big Flamp

/obj/machinery/light/bigfloorlamp
	icon = 'icons/obj/lighting32x64.dmi'
	icon_state = "big_flamp1"
	base_state = "big_flamp"
	desc = "A set of tube lights on a raised, solid fixture"
	shows_alerts = FALSE
	density = TRUE
	anchored = TRUE
	plane = MOB_PLANE
	layer = ABOVE_MOB_LAYER
	construct_type = /obj/machinery/light_construct/bigfloorlamp
	overlay_above_everything = TRUE

/obj/machinery/light/bigfloorlamp/flicker
	auto_flicker = TRUE

// Fairy lights

/obj/item/light/bulb/smol
	brightness_range = 1
	brightness_power = 0.5

	nightshift_range = 1
	nightshift_power = 0.25

/obj/machinery/light/small/fairylights
	icon = 'icons/obj/lighting.dmi'
	icon_state = "fairy_lights1"
	base_state = "fairy_lights"
	desc = "A set of lights on a long string of wire, anchored to the walls."
	light_type = /obj/item/light/bulb/smol
	shows_alerts = FALSE
	anchored = TRUE
	plane = ABOVE_MOB_PLANE
	layer = ABOVE_MOB_LAYER
	construct_type = null
	overlay_color = LIGHT_COLOR_INCANDESCENT_BULB
	overlay_above_everything = TRUE
	color = "#3e5064"

/obj/machinery/light/small/fairylights/broken(skip_sound_and_sparks = FALSE as num)
	return

/obj/machinery/light/small/fairylights/flicker
	auto_flicker = TRUE

/obj/machinery/light/lamppost
	icon = 'icons/obj/lighting32x64.dmi'
	icon_state = "lamppost1"
	base_state = "lamppost"
	desc = "A tall lampost that extends over an area"
	light_type = /obj/item/light/bulb
	shows_alerts = FALSE
	anchored = TRUE
	plane = ABOVE_MOB_PLANE
	layer = ABOVE_MOB_LAYER
	construct_type = null
	overlay_color = LIGHT_COLOR_INCANDESCENT_BULB
	overlay_above_everything = TRUE

/obj/item/light/bulb/torch
	brightness_range = 6
	color = "#fabf87"
	brightness_color = "#fabf87"
	init_brightness_range = 6

/obj/machinery/light/small/torch
	icon = 'icons/obj/lighting.dmi'
	name = "wall torch"
	icon_state = "torch1"
	base_state = "torch"
	desc = "A small torch held in a wall sconce."
	light_type = /obj/item/light/bulb/torch
	shows_alerts = FALSE
	anchored = TRUE
	construct_type = null
	overlay_color = LIGHT_COLOR_INCANDESCENT_BULB

/// A wall torch is no socket to smash or fill.
CAPABILITIES(/obj/machinery/light/small/torch)
	configure(light_glow(range = 6, power = 1, color = "#fabf87"))
	configure(uses_power(idle = 2, active = 12, channel = LIGHT))
	// a wall torch is no socket to smash
	without("melee_hit")
	without("insert")
	without("hit")

/obj/machinery/light/broken
	icon_state = "tube-broken"

/// Declared setup: break mapped light, after the complete parent chain.
/obj/machinery/light/broken/proc/break_mapped_light() as null
	broken()

/obj/machinery/light/broken/small
	icon_state = "bulb-broken"

/// Declared setup: break mapped small light, after the complete parent chain.
/obj/machinery/light/broken/small/proc/break_mapped_small_light() as null
	broken()

/// A floor lamp: a shade turns the switch into a hand toggle, the wrench bolts it down, the screwdriver takes the shade off. A silicon touch toggles
/// it too (it has no emergency lighting of its own to toggle).
CAPABILITIES(/obj/machinery/light/flamp)
	configure(light_glow(range = 6, power = 1, color = "#FFFEB8"))
	configure(uses_power(idle = 2, active = 12, channel = LIGHT))
	setup(PROC_REF(start_up_lamp))
	click_order(BIND_HAND, "toggle", "remove")
	click_order(TOOL_SCREWDRIVER, "remove_shade", "open_casing")
	anchor()
	op("add_shade", item(/obj/item/lampshade), when(not(nameof(lamp_shade))), wait(0), then(PROC_REF(shade_on)))
	op("remove_shade", tool(TOOL_SCREWDRIVER), when(nameof(lamp_shade)), wait(0), then(PROC_REF(shade_off)))
	op("toggle", hand(), label("Toggle"), when(nameof(lamp_shade)), when(req_empty_hand()), wait(0),
		needs(req(PROC_REF(has_light_in_fitting))), then(PROC_REF(toggle_lamp)))
	extend("open_casing", when(not(nameof(lamp_shade))))

/obj/machinery/light/flamp/proc/has_light_in_fitting(datum/act/op/A) /*returns: path*/
	return status != LIGHT_EMPTY ? null : /datum/msg/light/no_bulb

MSG_DEF_SELF(light/no_bulb, "There is no bulb in this light.")

/obj/machinery/light/flamp/proc/shade_on(datum/act/op/A) as num
	if(!consume(A.held, A.actor))
		return OP_REFUSED
	set_lamp_shade(1)
	return OP_OK

/obj/machinery/light/flamp/proc/shade_off(datum/act/op/A) as num
	playsound(src, sounds_of(A.held).use, 75, TRUE)
	act_message(A.actor, src, MSG_SELF("You remove %T%'s lamp shade."), MSG_OTHERS("[A.actor.name] removes %T%'s lamp shade."), MSG_BLIND("You hear a noise."))
	set_lamp_shade(FALSE)
	new /obj/item/lampshade(loc)
	return OP_OK

/obj/machinery/light/flamp/proc/toggle_lamp(datum/act/op/A) as num
	if(on)
		set_on(0)
		refresh_light()
	else
		set_on(has_power())
		refresh_light()
	return OP_OK

/// A multitool on a fixture with a working bulb tunes that bulb.
/obj/machinery/light/proc/bulb_can_be_tuned(datum/act/A) as num
	return status != LIGHT_BROKEN && status != LIGHT_EMPTY

/obj/machinery/light/proc/tune_needs_number(datum/act/op/A) as num
	var/datum/prompt/choice = A.step_answer("what")
	return choice && (choice.value in list(LIGHT_TUNE_RANGE, LIGHT_TUNE_POWER, LIGHT_TUNE_NIGHT_RANGE, LIGHT_TUNE_NIGHT_POWER))

/obj/machinery/light/proc/tune_needs_color(datum/act/op/A) as num
	var/datum/prompt/choice = A.step_answer("what")
	return choice && (choice.value in list(LIGHT_TUNE_COLOR, LIGHT_TUNE_NIGHT_COLOR))

/obj/machinery/light/proc/tuned(datum/act/op/A) as num
	var/obj/item/light/B = bulb()
	return B ? B.apply_tune(A) : OP_REFUSED

CAPABILITIES(/obj/machinery/light/broken)
	setup(PROC_REF(break_mapped_light))

CAPABILITIES(/obj/machinery/light/broken/small)
	setup(PROC_REF(break_mapped_small_light))
