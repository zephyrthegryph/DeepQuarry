/// Machine uid numbers (and the supermatter's, which shares the sequence).
SERIAL_DEF(machinery, 1, FALSE)

/*
Overview:
	Used to create objects that need a per step proc call.  Default definition of 'New()'
	stores a reference to src machine in global 'machines list'.  Default definition
	of 'Del' removes reference to src machine in global 'machines list'.

Class Variables:

	use_power (num)
		current state of auto power use.
		Possible Values:
			USE_POWER_OFF:0 -- no auto power use
			USE_POWER_IDLE:1 -- machine is using power at its idle power level
			USE_POWER_ACTIVE:2 -- machine is using power at its active power level

	active_power_usage (num)
		Value for the amount of power to use when in active power mode

	idle_power_usage (num)
		Value for the amount of power to use when in idle power mode

	power_channel (num)
		What channel to draw from when drawing power for power mode
		Possible Values:
			EQUIP:0 -- Equipment Channel
			LIGHT:2 -- Lighting Channel
			ENVIRON:3 -- Environment Channel

	component_parts (list)
		A list of component parts of machine used by frame based machines.

	panel_open (num)
		Whether the panel is open

	uid (num)
		Unique id of machine across all machines.

	next_serial(machinery)
		Next uid value in sequence (the machinery serial kind)

	stat (bitflag)
		Machine status bit flags.
		Possible bit flags:
			BROKEN:1 -- Machine is broken
			NOPOWER:2 -- No power is being supplied to machine.
			POWEROFF:4 -- tbd
			MAINT:8 -- machine is currently under going maintenance.
			EMPED:16 -- temporary broken by EMP pulse

Class Procs:
	Initialize(mapload)                     'game/machinery/machine.dm'

	Destroy()                     'game/machinery/machine.dm'

	get_power_usage()            'game/machinery/machinery_power.dm'
		Returns the amount of power this machine uses every machine pipeline frame.
		Default definition uses 'use_power', 'active_power_usage', 'idle_power_usage'

	powered(chan = CURRENT_CHANNEL)         'game/machinery/machinery_power.dm'
		Checks to see if area that contains the object has power available for power
		channel given in 'chan'.

	use_power_oneoff(amount, chan=CURRENT_CHANNEL)   'game/machinery/machinery_power.dm'
		Deducts 'amount' from the power channel 'chan' of the area that contains the object.

	power_change()               'game/machinery/machinery_power.dm'
		Called by the area that contains the object when ever that area under goes a
		power state change (area runs out of power, or area channel is turned off).

	RefreshParts()               'game/machinery/machine.dm'
		Called to refresh the variables in the machine that are contributed to by parts
		contained in the component_parts list. (example: glass and material amounts for
		the autolathe)

		Default definition does nothing.

	assign_uid()               'game/machinery/machine.dm'
		Called by machine to assign a value to the uid variable.

	process()                  'game/machinery/machine.dm'
		Called by the 'master_controller' once per game tick for each machine that is listed in the 'machines' list.

	Compiled by Aygar
*/

/obj/machinery
	material_template = /datum/material_template/machine_part
	material_total = 5 * SHEET_MATERIAL_AMOUNT
	name = "machinery"
	icon = 'icons/obj/stationobjs.dmi'
	w_class = ITEMSIZE_NO_CONTAINER
	layer = UNDER_JUNK_LAYER

	var/use_power = USE_POWER_IDLE as num
		//0 = dont run the auto
		//1 = run auto, use idle
		//2 = run auto, use active
	/// The area the machine draws its power through, as a relation (the other end of the area's power_machines): the machine contributes
	/// its draw to that area's demand stats and reads that area's channels for its power. Written only by the base machine's own area
	/// handling (rel_set() in Initialize and area_changed()).
	var/tmp/area/power_area // ALLOW(base_vars): the machine-to-area relation (links() in this block) that area_gives_equip() and its siblings and the three demand contributions read; every powered machine has one, set by machinery_power.dm on move, so no subset of types could hold it
	/// The has_power reading power_change() last acted on: a flip is a difference from it (power_change()'s result).
	var/tmp/power_seen = TRUE as num // ALLOW(base_vars): the has_power reading power_change() last acted on; about 144 hand calls of power_change() across types reach it besides the on_change hook, so it dedups on every machine type, not one capability
	/// The part objects adopt_parts() found in CONTAINER_SLOT_INTERNALS:
	/// null until then. The circuit board is not in this list; see `circuit`.
	var/list/component_parts = null //: list(/obj/item)
	var/tmp/uid //: num
	/// The board itself, made from machine_rules_of(src).circuit_type (a mapped machine makes it on first use: board()).
	var/obj/item/circuitboard/circuit = null


SETTER(/obj/machinery, use_power)

MSG_DEF_SELF(machine/robot_remote_unavailable, "not possible right now")

CAPABILITIES(/obj/machinery)
	section(lazy_state, "Rare state, one lazy row per feature in an engine table (storage contract): machinery_misc")
	lazy_state(machinery_misc, /datum/machinery_misc_state)
	configure(movable_motion(blocks_emissive = EMISSIVE_BLOCK_GENERIC))
	machine_rules(maintenance_flags = NONE)
	machine_usage(click_volume = 40, interact_offline = 0, wrench_time = 0, weld_time = 2 SECONDS) // how it is used and serviced: a type trait (code/game/machinery/machine_usage.dm)
	uses_power(channel = EQUIP, idle = 0, active = 0) // what it draws: a type trait (machinery_power.dm); a subtype configure()s what it changes
	silicon_hand(tier = OP_PRIORITY_DEFAULT - 100) // the AI's Use of a machine is the hand's
	// Non-harm clicks reach matching machine interactions, never the inherited item strike.
	extend("melee_hit", when(req_on_origin(ORIGIN_CLICK | ORIGIN_MENU, req_stance(I_HURT))))
	op("robot_remote_blocked", inputs(hand(), item(/obj/item), remote(), menu()), ungated(), priority(OP_PRIORITY_SUBVERT + 1), label("Blocked"),
		when(all_of(req(/mob/living/silicon/robot, of = ON_ACTOR), any_of(req_on_origin(ORIGIN_MENU), req(PROC_REF(robot_remote_blocked))))),
		needs(req_on_origin(ORIGIN_MENU, req(PROC_REF(robot_remote_blocked), because = MSG(machine/robot_remote_unavailable)))), then(TYPE_PROC_REF(/atom, op_swallow)))
	contributes(STAT_OPERABLE, STAT_INTACT, key = "intact_operable", reason = MSG(machine/inoperable))
	contributes(STAT_OPERABLE, not(STAT_IN_MAINTENANCE), key = "maint_operable", reason = MSG(machine/inoperable))
	// The grid's reading: the machine has power while its area's channel is energized (the area's tracked channel vars, one hop through power_area).
	// The area's channel flip reaches every machine through this read (its generated deps invalidate it). A type that runs on its own supply, or
	// delays its loss, drops this entry by its key and says its own.
	// One contribution per channel, active while the machine draws on that channel and reading only that channel's var: a flip of one channel
	// marks and re-evaluates the machines on it, not every machine in the area (an APC stepping a channel down is a common event).
	when_proc(TYPE_PROC_REF(/obj/machinery, draws_equip), contributes(STAT_HAS_POWER, TYPE_PROC_REF(/obj/machinery, area_gives_equip), key = "area_power_equip", reason = MSG(power/unpowered), reads = list(USES_POWER_KEY, "power_area.requires_power", "power_area.power_equip")), reads = list(USES_POWER_KEY))
	when_proc(TYPE_PROC_REF(/obj/machinery, draws_light), contributes(STAT_HAS_POWER, TYPE_PROC_REF(/obj/machinery, area_gives_light), key = "area_power_light", reason = MSG(power/unpowered), reads = list(USES_POWER_KEY, "power_area.requires_power", "power_area.power_light")), reads = list(USES_POWER_KEY))
	when_proc(TYPE_PROC_REF(/obj/machinery, draws_environ), contributes(STAT_HAS_POWER, TYPE_PROC_REF(/obj/machinery, area_gives_environ), key = "area_power_environ", reason = MSG(power/unpowered), reads = list(USES_POWER_KEY, "power_area.requires_power", "power_area.power_environ")), reads = list(USES_POWER_KEY))
	contributes(STAT_OPERABLE, STAT_HAS_POWER, key = "power_operable")
	// A flip of has_power, whatever wrote it (the area's channel, an override's contribution, a hold): the machine acts on it. The stat reads the
	// area's tracked channel vars, so a channel write reaches every machine on it through this hook at the next drain; nothing walks the area.
	// The hook runs on every publish of the stat, not on a difference from a value of its own: power_change() also acts by hand (an area's
	// after_init, a move), so power_seen is the one record of what the machine last acted on and power_change() compares against it.
	on_change(cond_published("stat:[STAT_HAS_POWER]"), ANY, then(PROC_REF(has_power_changed)))
	// The machine's draw is a contribution to its area's demand on the channel it is on (doc/rewrite/power_grid.md): no tally to keep.
	links(/obj/machinery::power_area, /area::power_machines, b_many = TRUE)
	// Keyed so that a machine that never draws (unpowered_machine(), a pipe) drops them and never joins its area's power at all.
	when_proc(TYPE_PROC_REF(/obj/machinery, draws_equip), contributes_to(nameof(power_area), STAT_DEMAND_EQUIP, TYPE_PROC_REF(/obj/machinery, power_demand), key = MACHINE_DEMAND_EQUIP_KEY, reads = list("use_power", USES_POWER_KEY)), reads = list(USES_POWER_KEY))
	when_proc(TYPE_PROC_REF(/obj/machinery, draws_light), contributes_to(nameof(power_area), STAT_DEMAND_LIGHT, TYPE_PROC_REF(/obj/machinery, power_demand), key = MACHINE_DEMAND_LIGHT_KEY, reads = list("use_power", USES_POWER_KEY)), reads = list(USES_POWER_KEY))
	when_proc(TYPE_PROC_REF(/obj/machinery, draws_environ), contributes_to(nameof(power_area), STAT_DEMAND_ENVIRON, TYPE_PROC_REF(/obj/machinery, power_demand), key = MACHINE_DEMAND_ENVIRON_KEY, reads = list("use_power", USES_POWER_KEY)), reads = list(USES_POWER_KEY))
	owns_one(nameof(circuit), /obj/item/circuitboard, starts = PROC_REF(start_circuit))
	owns_many(nameof(component_parts))
	param(nameof(dir_at_make), pos = 1, keep = FALSE)
	setup(PROC_REF(machine_start), mapload = TRUE)
	setup(PROC_REF(machine_power_start))
	section(maintenance, "The panel, deconstruct, secure and weld repair that the type's maintenance_flags offer (machinery_maintenance.dm)")
	op("machine_panel", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT - 1), wait(0), label("Open maintenance panel"),
		when_proc(PROC_REF(maint_offers_panel)), when(not(nameof(panel_open))), says(MSG(interaction/maintenance_panel/open)), then(PROC_REF(toggle_maintenance_panel)))
	op("machine_panel_close", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT - 1), wait(0), label("Close maintenance panel"),
		// ALLOW(door_gates): tried as at(SPACE_PANEL): it fails the declare check op_clash against machine_panel (one screwdriver, one hand), and a space(SPACE_PANEL) on every machine regates the vendors' wires, wrench and refill on their own panels (p2_vending tests); panel_open stays the door
		when_proc(PROC_REF(maint_offers_panel)), when(nameof(panel_open)), says(MSG(interaction/maintenance_panel/close)), then(PROC_REF(toggle_maintenance_panel)))
	op("machine_deconstruct", tool(TOOL_CROWBAR), priority(OP_PRIORITY_DEFAULT - 1), wait(0), label("Deconstruct"), when_proc(PROC_REF(maint_offers_frame)),
		needs(req(PROC_REF(maintenance_panel_open), because = MSG(interaction/maintenance_panel/closed))), then(PROC_REF(maintenance_deconstruct)))
	op("machine_anchor", tool(TOOL_WRENCH), priority(OP_PRIORITY_DEFAULT - 1), wait(PROC_REF(maintenance_wrench_wait)), label("Secure"),
		when_proc(PROC_REF(maint_offers_wrench)), when(not(nameof(anchored))), needs(req(PROC_REF(maintenance_panel_shut))),
		begins(MSG(start/interaction/machine_anchor/secure)), says(MSG(interaction/machine_anchor/secure)), then(PROC_REF(toggle_maintenance_anchor)))
	op("machine_unanchor", tool(TOOL_WRENCH), priority(OP_PRIORITY_DEFAULT - 1), wait(PROC_REF(maintenance_wrench_wait)), label("Unsecure"),
		when_proc(PROC_REF(maint_offers_wrench)), when(nameof(anchored)), needs(req(PROC_REF(maintenance_panel_shut))),
		begins(MSG(start/interaction/machine_anchor/unsecure)), says(MSG(interaction/machine_anchor/unsecure)), then(PROC_REF(toggle_maintenance_anchor)))
	op("machine_repair", lit_welder(fuel = 0), priority(OP_PRIORITY_DEFAULT - 1), wait(PROC_REF(maintenance_weld_wait)), label("Repair"), when_proc(PROC_REF(maint_offers_repair)),
		needs(req(PROC_REF(maintenance_is_damaged))), says(MSG(interaction/machine_repair)), then(PROC_REF(maintenance_repair)))
	owns_one(nameof(paicard), on_destroy = ON_DESTROY_CONTAINED)

REGISTRY_MEMBERSHIP(/obj/machinery, REGISTRY_MACHINES)

/// A machine's board and default parts are made with it (owns_one(circuit, starts =)): the board is the one machine_rules(circuit_type =) names (a path or a
/// VARIANT() reference; an instance a map put in `circuit` is kept). The board is made inside the machine, then the parts default_parts() lists.
/// A machine the map makes keeps its board as data (the machinery_misc stock_circuit field) until board() is asked for it; its default parts are still made.
/obj/machinery/proc/start_circuit(current /*: /obj/item/circuitboard */, mapload as num) as /datum
	if(isdatum(current))
		return current
	current = machine_rules_of(src).circuit_type
	if(isnull(current))
		return null
	if(mapload)
		STATE_SET(src, machinery_misc, stock_circuit, current)
		create_spawn_contents(default_parts(current))
		return null
	var/obj/item/circuitboard/board = variant_new(current, src)
	if(!istype(board))
		return null
	create_spawn_contents(default_parts(board))
	return board

/// The machine's board, made from stock_circuit the first time it is needed (a mapped machine's board is data until then).
/obj/machinery/proc/board() as /obj/item/circuitboard
	var/stock = circuit ? null : STATE_PEEK(src, machinery_misc, stock_circuit)
	if(stock)
		STATE_SET(src, machinery_misc, stock_circuit, null)
		var/obj/item/circuitboard/B = variant_new(stock, src)
		if(istype(B))
			rel_set(src, nameof(circuit), B)
	return circuit

/// Whether the machine has a board, real or still data.
/obj/machinery/proc/holds_board(datum/act/A) as num
	return !!(circuit || STATE_PEEK(src, machinery_misc, stock_circuit))

/// What a machine is made with besides its board, as a spawn list: the board's req_components. A type whose board declares none lists its parts itself.
/// `board` is the board or the path / VARIANT() it is made from.
/obj/machinery/proc/default_parts(board /*: /obj/item/circuitboard */) as /list /*returns: list(path = num)*/
	var/list/parts = list()
	var/list/req = type_var_lookup(board, "req_components")
	for(var/comp_path in req)
		var/comp_amt = req[comp_path]
		if(comp_amt)
			parts[comp_path] = (parts[comp_path] || 0) + comp_amt
	return parts

/// The facing a machine is built with (its constructor param).
/obj/machinery/var/dir_at_make /* ALLOW(base_vars): the param() var for new /obj/machinery/x(loc, dir) (pos = 1); a param is a var of the type that declares it, read once by machine_start's set_dir() and reset (keep = FALSE) */ //: num|null

/// A machine faces the way it is built, may start switched off or broken and, made after the map, checks its power once it is made.
/obj/machinery/proc/machine_start(mapload as num) as null
	if(starts_switched_off())
		set_switched_on(FALSE)
	if(starts_broken())
		set_broken_condition(TRUE)
	if(isnum(dir_at_make))
		set_dir(dir_at_make)
	if(!mapload)
		power_change()

/// The installed board is owns_one() (phase 4 deletes it); every other leftover in the internals slot (SLOT_DROP_HOLDER) is deleted
/// by the core /atom/movable Destroy(). An occupant left in the internals is put out by the destroy transaction's contents phase instead
/// (machine_internals spills, stock.dm): a human is moved to where the machine is and has its view reset, which no slot policy does.
/obj/machinery/internals_spill(atom/movable/thing)
	if(!istype(thing, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = thing
	if(loc)
		ledger_force_move(H, loc, LEDGER_MOVE_FORCED | LEDGER_MOVE_DESTROYING)
	else
		H.moveToNullspace() // a machine destroyed in nullspace puts its occupant out to nullspace: it must not go with the machine
	H.reset_perspective()

/// One-off power draw from the machine's area. The library's machine capabilities (fabricators) pay through these; the draw channel
/// is the machine's own (`power_of`, code/content/machinery/machinery_power.dm).
// DEPRECATED! - USE use_power_oneoff() instead!
/obj/machinery/proc/use_power(amount as num, chan = -1 as num) as num // defaults to power_channel
	return src.use_power_oneoff(amount, chan);

// This will have this machine have its area eat this much power next tick, and not afterwards. Do not use for continued power draw.
// Returns actual amount drawn (In theory this could be less than the amount asked for. In pratice it won't be FOR NOW)
/obj/machinery/proc/use_power_oneoff(amount as num, chan = CURRENT_CHANNEL as num) as num
	var/area/A = get_area(src)		// make sure it's in an area
	if(!A)
		return
	if(chan == CURRENT_CHANNEL)
		chan = power_of(src).channel
	return A.use_power_oneoff(amount, chan)

// Check if we CAN use a given amount of extra power as a one off. Returns amount we could use without actually using it.
// For backwards compatibilty this returns true if the channel is powered. This is consistant with pre-static-power
// behavior of APC powerd machines, but at some point we might want to make this a bit cooler.
/obj/machinery/proc/can_use_power_oneoff(amount as num, chan = CURRENT_CHANNEL as num) as num
	if(powered(chan))
		return amount // If channel is powered then you can do it.
	return 0

/// What this machine draws while active (its own value once one was set at run time). The library's machine capabilities (fabricators)
/// price a run by it without naming the power trait (`power_of`, code/content/machinery/machinery_power.dm).
/obj/machinery/proc/active_power_draw() as num
	return power_of(src).active

/// What a machine type declares it draws while active (no instance).
/proc/active_power_draw_of_type(type /*: path */) as num
	return power_of_type(type).active

/// TRUE for a type that is made with its own switch off (cookers).
/obj/machinery/proc/starts_switched_off() as num
	return FALSE

/// TRUE for a type that is made broken (a wreck placed as a warning).
/obj/machinery/proc/starts_broken() as num
	return FALSE

/// The declared start condition of a machine's started work (started_work(starts = PROC_REF(step_start_condition))): TRUE when it has work
/// right away at initialization (mapped on, holding fuel, timing). Default FALSE.
// Inspectable material makeup retained from the frame and installed parts: lazy state field material_component_manifest (a list).
// Whole-machine EMP rejection supplied by insulating component materials: lazy state field material_emp_resistance (default 0).

/obj/machinery/proc/step_start_condition() as num
	return FALSE

/obj/machinery/emp_act(severity as num, recursive as num)
	var/emp_resistance = STATE_PEEK(src, machinery_misc, material_emp_resistance)
	if(emp_resistance && prob(emp_resistance))
		return EMP_PROTECT_ALL
	. = ..()
	if (. & EMP_PROTECT_SELF)
		return
	if(use_power && !has_condition())
		use_power(7500/severity)

		var/obj/effect/overlay/pulse2 = new /obj/effect/overlay(src.loc)
		pulse2.set_icon('icons/effects/effects.dmi')
		pulse2.set_icon_state("empdisable")
		pulse2.name = "emp sparks"
		pulse2.set_anchored(TRUE)
		pulse2.set_dir(pick(GLOB.cardinal))
		pulse2.expire(1 SECOND)

/obj/machinery/vv_edit_var(var_name as text, new_value as num|text)
	if(var_name == NAMEOF(src, use_power))
		set_use_power(new_value)
		return TRUE
	else if(var_name == "power_channel") // the uses_power() trait's values are not vars; VV edits them by their old names
		update_power_channel(new_value)
		return TRUE
	else if(var_name == "idle_power_usage")
		update_idle_power_usage(new_value)
		return TRUE
	else if(var_name == "active_power_usage")
		update_active_power_usage(new_value)
		return TRUE
	return ..()

/// Reads var_name's declared value for a bare type `path` (roadmap C6): one
/// transient instance, made and qdel'd once per (path, var_name) and cached
/// after that. `path` might be any subtype (a stock part, a circuit board, an
/// smes_coil, ...), so a typed local can't be used to read it -- a typed
/// local's `.` member access binds to its DECLARED type at compile time,
/// which for a subtype path silently reads the wrong (base type's) value.
/// The `:` operator would dispatch correctly, but AGENTS.md §3b forbids it
/// for subtype access; this reads the same data through a real instance and
/// the built-in per-datum `vars` list instead, which is always dynamic.
PROC_SUMMARY(/proc/type_var_lookup) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/type_var_lookup(path /*: /obj/item/circuitboard|path */, var_name as text) /*returns: json|path|/datum|/file|/icon*/
	// A caller may already hold an instance (the board) rather than a bare
	// path: read it
	// directly, since it already IS "a real instance" of its own exact type.
	if(istext(path)) // a VARIANT() reference: the row's value, else the parent type's
		var/list/row = variant_vars(saved_type_path(path), variant_key(path))
		if(row && (var_name in row))
			return row[var_name]
		path = saved_type_path(path)
	if(!ispath(path))
		var/atom/instance = path
		return instance?.get_var_by_name(var_name)
	var/static/list/cache = list() // ALLOW(cache): type-var probe; values can be shared type-default lists handed to callers that may mutate
	var/cache_key = "[path]#[var_name]"
	if(cache_key in cache)
		return cache[cache_key]
	// The probe instance is kept alive (never qdel'd), one per path, reused
	// across every var_name asked of it. A list-valued var (req_components)
	// is very often the SAME shared list reference as every other instance
	// of that type gets by default (DM does not deep-copy a `list(...)`
	// compile-time default per instance) -- qdel'ing the probe could run
	// Destroy() cleanup that clears that list in place and corrupt it for
	// every real instance of the type, not just this throwaway one.
	var/atom/instance = proto_of(path)
	var/value = instance.get_var_by_name(var_name)
	cache[cache_key] = value
	return value

/// Returns the sum of the rating values of all installed parts that are
/// subtypes of part_type (roadmap C6): the parts in CONTAINER_SLOT_INTERNALS.
/obj/machinery/proc/total_component_rating_of_type(part_type /*: path */) as num
	. = 0
	for(var/obj/item/stock_parts/P in slot_contents(CONTAINER_SLOT_INTERNALS))
		if(istype(P, part_type))
			. += P.rating

/// Alias of total_component_rating_of_type(), named to match get_part_count().
/obj/machinery/proc/get_part_rating(part_type /*: path */) as num
	return total_component_rating_of_type(part_type)

/// Returns how many installed parts are subtypes of part_type, in
/// CONTAINER_SLOT_INTERNALS (roadmap C6).
/obj/machinery/proc/get_part_count(part_type /*: path */) as num
	. = 0
	for(var/obj/item/stock_parts/P in slot_contents(CONTAINER_SLOT_INTERNALS))
		if(istype(P, part_type))
			.++

/// What the machine holds besides its board and its parts (the things put into it).
/obj/machinery/proc/loose_contents() as /list /*returns: list(/atom)*/
	return (contents - (component_parts || list())) - circuit

/// Adopts what is in CONTAINER_SLOT_INTERNALS: the board becomes `circuit` if
/// none is held, everything else becomes `component_parts`. A no-op once
/// component_parts is already a list, so it's safe to call defensively before
/// anything that reads or moves the parts: deconstruction, an RPED swap, admin
/// var edits.
/obj/machinery/proc/adopt_parts() as null
	if(component_parts)
		return
	rel_take_all(src, nameof(component_parts))
	adopt_internals()

/// Takes every unowned item in CONTAINER_SLOT_INTERNALS as the board (when none is held) or a part. Things put in later (a microwave's
/// ingredients) arrive after this and stay loose.
/obj/machinery/proc/adopt_internals() as null
	for(var/obj/item/I in slot_contents(CONTAINER_SLOT_INTERNALS))
		if(owner_of(I)) // already held by a var (an APC's cell, a camera's assembly): not a loose part
			continue
		if(istype(I, /obj/item/circuitboard))
			if(!circuit)
				rel_set(src, nameof(circuit), I)
		else
			rel_add(src, nameof(component_parts), I)

// Duplicate of below because we don't want to fuck around with CanUseTopic in TGUI
// TODO: Replace this with can_interact from /tg/
/obj/machinery/tgui_status(mob/user)
	if(!usage_of(src).interact_offline && (!operable()))
		return STATUS_CLOSE
	return ..()

/obj/machinery/CanUseTopic(mob/user)
	if(!usage_of(src).interact_offline && (!operable()))
		return STATUS_CLOSE
	return ..()

////////////////////////////////////////////////////////////////////////////////////////////

/// Machines take the AI's Use as a hand's (silicon_hand()), but a cyborg looking
/// through a camera can't remotely control them (old /obj/machinery/attack_ai). Offered
/// only while that holds, so it doesn't compete with a machine's own silicon interactions.
/// machinery_maintenance.dm declares the machine's other interactions.

/obj/machinery/proc/robot_remote_blocked(datum/act/op/A) /*returns: path*/
	// Sample the current input actor; menu samples are rebuilt rather than cached.
	return (read_once(A.actor.is_remote_viewing())) ? null : /datum/msg/req_failed

/// The checks every machine's hand interactions pass behind (see machine_use_blocker() for the Menu's version).
/obj/machinery/hand_gate(mob/user as mob)

	if(!operable())
		return 1
	if(user.lying || user.stat)
		return 1
	if(!user.IsAdvancedToolUser())
		to_chat(user, span_warning("You don't have the dexterity to do this!"))
		return 1
	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		if(H.injury_load(INJURY_CATEGORY_NEURAL) >= 55)
			visible_message(span_warning("[H] stares cluelessly at [src]."))
			return 1
		else if(prob(H.injury_load(INJURY_CATEGORY_NEURAL)))
			to_chat(user, span_warning("You momentarily forget how to use [src]."))
			return 1

	if(usage_of(src).interface_sound && istype(user, /mob/living/carbon))
		playsound(src, usage_of(src).interface_sound, usage_of(src).click_volume)

	add_fingerprint(user)

	return ..()

MSG_DEF_SELF(machine/not_working, "It isn't working.")
MSG_DEF_SELF(machine/cant_reach, "You can't reach it like this.")
MSG_DEF_SELF(machine/no_dexterity, "You don't have the dexterity.")

/// The hand needs what the machinery hand gate needs: power, posture and dexterity.
/obj/machinery/op_hand_refusal(datum/act/op/A)
	return hand_refusal(A)

/obj/machinery/proc/hand_refusal(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	if(!operable())
		return /datum/msg/machine/not_working
	if(user?.lying || user?.stat)
		return /datum/msg/machine/cant_reach
	if(!user?.IsAdvancedToolUser())
		return /datum/msg/machine/no_dexterity
	return null

/// The parts changed: a machine recomputes what its parts rate (until the machine track turns this into components(slots)).
/obj/machinery/proc/RefreshParts() as null
	return

/// Finalize the physical machine from its real installed parts. Individual
/// machines still calculate functional ratings in RefreshParts(); this common
/// pass retains their materials and supplies chassis/EMP behavior.
/obj/machinery/proc/finalize_material_assembly() as num
	var/list/manifest /*: list(text) */ = list()
	var/total_integrity = 0
	var/total_dielectric = 0
	var/part_count = 0
	for(var/obj/item/part as anything in component_parts)
		var/datum/material/material = part.primary_construction_material() || part.get_material()
		if(!material)
			continue
		part_count++
		total_integrity += material.toughness * MATERIAL_HP_PER_TOUGHNESS
		total_dielectric += material.dielectric_strength()
		manifest += "[part.name]: [material.display_name]"
	STATE_SET(src, machinery_misc, material_component_manifest, length(manifest) ? manifest : null)
	if(!part_count)
		return FALSE
	var/integrity_factor = clamp((total_integrity / part_count) / 150, 0.5, 2.5)
	set_max_integrity(max(1, round(initial(max_integrity) * integrity_factor)))
	if(atom_rules_of(src).uses_integrity)
		update_integrity(max_integrity)
	STATE_SET(src, machinery_misc, material_emp_resistance, clamp(round(total_dielectric / part_count * 0.6), 0, 75))
	return TRUE

/obj/machinery/examine(mob/user)
	. = ..()
	var/list/manifest = STATE_PEEK(src, machinery_misc, material_component_manifest)
	if(length(manifest))
		. += span_notice("Installed material parts: [jointext(manifest, "; ")].")

/obj/machinery/proc/assign_uid() as null
	set_uid(next_serial(machinery))

/obj/machinery/proc/state(msg as text) as null
	for(var/mob/O in exterior_hearers(src, null))
		O.show_message("[icon2html(src,O.client)] " + span_notice("[msg]"), 2)

/obj/machinery/proc/ping(text=null as text) as null
	if(!text)
		text = "\The [src] pings."

	state(text, "blue")
	play_sfx(src, SFX_MACHINES_PING)

/obj/machinery/proc/shock(mob/user, prb as num) as num
	if(!operable())
		return 0
	if(!prob(prb))
		return 0
	fx_sparks(src, 5)
	if(electrocute_mob(user, get_area(src), src, 0.7))
		var/area/temp_area = get_area(src)
		if(temp_area)
			var/obj/machinery/power/apc/temp_apc = temp_area.get_apc()

			if(temp_apc && temp_apc.terminal && temp_apc.terminal.power_region)
				power_warn(temp_apc.terminal.power_region)
		if(user.has_status(STAT_STUNNED))
			return 1
	return 0

/// Kept for the ~85 existing call sites in individual machines' Initialize().
/// The board and its default parts were made with the machine (start_circuit()).
/obj/machinery/proc/default_apply_parts() as null
	rel_take_all(src, nameof(component_parts))
	adopt_internals() // the default parts are the machine's from the start, so loose_contents() never counts them as things put in
	RefreshParts()

/obj/machinery/proc/default_use_hicell() as /obj/item/cell
	adopt_parts()
	var/obj/item/cell/C = locate_in_list(component_parts, /obj/item/cell)
	if(C)
		own_take_member(src, nameof(component_parts), C)
		spent(C)
		// Made in nullspace: new(src) already put it inside, and the move then refused ("it is already there").
		C = new /obj/item/cell/high()
		move_into(src, CONTAINER_SLOT_INTERNALS, C)
		rel_add(src, nameof(component_parts), C)
		RefreshParts()
		return C

/obj/machinery/proc/default_part_replacement(mob/user, obj/item/storage/part_replacer/R /*: /atom/movable */) as num
	var/parts_replaced = FALSE
	if(!istype(R))
		return 0
	if(!board())
		return 0
	adopt_parts()
	to_chat(user, span_notice("Following parts detected in [src]:"))
	for(var/obj/item/C in component_parts)
		to_chat(user, span_notice("    [C.name]"))
	if(panel_open || global.panel_open(src) || !R.panel_req) // the legacy panel var, or the panel() capability's key
		var/list/req = type_var_lookup(circuit, "req_components")
		var/P
		for(var/obj/item/A in component_parts)
			for(var/T in req)
				if(ispath(A.type, T))
					P = T
					break
			for(var/obj/item/B in contents_of(R))
				if(istype(B, P) && istype(A, P))
					if(B.get_rating() > A.get_rating())
						R.remove_from_storage(B, src, user)
						R.insert_item(A, user, TRUE)
						own_take_member(src, nameof(component_parts), A)
						move_into(src, CONTAINER_SLOT_INTERNALS, B, user)
						own_move(B, src, nameof(component_parts))
						to_chat(user, span_notice("[A.name] replaced with [B.name]."))
						parts_replaced = TRUE
						break
		RefreshParts()
		if(parts_replaced)
			R.play_rped_sound()
	return 1

// This is it's own proc so it can be more easily found when looking for machines that can upgrade themselves from mapped parts
// Called from a mapped machine's after_init() pass
/obj/machinery/proc/apply_mapped_upgrades() as null
	return

/// Focused-hook implementation for monitor-style machines that dismantle directly
/// rather than exposing a maintenance panel.
MSG_DEF_SELF(machine/display_disconnecting, "You start disconnecting the monitor.")

/// A wall display's screwdriver (status displays, holopads, newscasters, account terminals): after 2 s the monitor comes off its board.
/// With no board the click is taken and nothing happens. Declared by each display: op("disconnect_display", ...) below.
/proc/display_disconnect_op() as /datum/entry
	return op("disconnect_display", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), wait(2 SECONDS), label("Disconnect monitor"),
		needs(req(TYPE_PROC_REF(/obj/machinery, has_board), silent = TRUE)), begins(MSG(machine/display_disconnecting)), then(TYPE_PROC_REF(/obj/machinery, display_disconnected)))

/obj/machinery/proc/has_board(datum/act/op/A) /*returns: path*/
	return holds_board() ? null : /datum/msg/req_silent

/obj/machinery/proc/display_disconnected(datum/act/op/A) as num
	if(broken_now())
		to_chat(A.actor, span_notice("The broken glass falls out."))
		new /obj/item/material/shard(loc)
	else
		to_chat(A.actor, span_notice("You disconnect the monitor."))
	return dismantle() ? OP_OK : OP_DECLINE

/// /obj signals from base of obj/deconstruct(): (disassembled)
ACTION(obj_deconstruct, disassembled as num, FIXED, notice = /datum/notice/obj_deconstruct)

/obj/machinery/proc/dismantle() as num
	PUBLISH(src, obj_deconstruct, disassembled = FALSE)
	play_sfx(src, SFX_ITEMS_CROWBAR)
	for(var/obj/I in contents)
		if(istype(I,/obj/item/card/id))
			I.forceMove(src.loc)

	if(!board())
		return 0
	adopt_parts()
	var/obj/structure/frame/A = new /obj/structure/frame(src.loc)
	var/obj/item/circuitboard/M = circuit
	M.forceMove(A)
	own_move(M, A, nameof(A.circuit)) // the board moves from the machine to the frame (CONTAINED there)
	A.set_anchored(TRUE)
	rel_set(A, nameof(A.frame_type), frame_type_copy(M.board_type)) // the board keeps its own
	if(A.frame_type.circuit)
		A.need_circuit = 0

	if(A.frame_type.frame_class == FRAME_CLASS_ALARM || A.frame_type.frame_class == FRAME_CLASS_DISPLAY)
		A.set_density(FALSE)
	else
		A.set_density(TRUE)

	if(A.frame_type.frame_class == FRAME_CLASS_MACHINE)
		for(var/obj/D in component_parts)
			D.forceMove(src.loc)
		if(A.components)
			rel_take_all(A, nameof(A.components))
		else
			rel_take_all(A, nameof(A.components))
		rel_take_all(src, nameof(component_parts))
		A.check_components()

	if(A.frame_type.frame_class == FRAME_CLASS_ALARM)
		A.set_state(FRAME_FASTENED)
	else if(A.frame_type.frame_class == FRAME_CLASS_COMPUTER || A.frame_type.frame_class == FRAME_CLASS_DISPLAY)
		if(broken_now())
			A.set_state(FRAME_WIRED)
		else
			A.set_state(FRAME_PANELED)
	else
		A.set_state(FRAME_WIRED)

	A.seed_native_frame_graph()
	A.set_dir(dir)
	A.set_pixel_x(pixel_x)
	A.set_pixel_y(pixel_y)
	A.update_desc()
	M.atom_deconstruct(TRUE, src) // the board stays in the frame (its CONTAINED circuit)
	destroyed(src, null, "deconstructed")
	return 1

/**
 * Machinery contents are the deterministic salvage from structural destruction.
 * /obj/deconstruct() moves those contents to the turf after this hook. Detach the
 * bookkeeping references first so Destroy() neither deletes the salvaged parts
 * nor reports them as stale component_parts.
 */
/obj/machinery/atom_deconstruct(disassembled = TRUE as num)
	board() // a board still data is salvage too
	adopt_parts()
	rel_take_all(src, nameof(component_parts))
	rel_take(src, nameof(circuit))
	return ..()

/obj/machinery/atom_destruction(damage_flag as num|text)
	if(destroy_effects_once(src)) // one per turf per blast (lifecycle/batch.dm)
		var/effects_started = TICK_USAGE
		play_sfx(src, SFX_MACHINES_MACHINE_DIE_SHORT)
		fx_sparks(src, 5, FALSE)
		KM_SLOW_INNER(effects_started, "machine destruction effects [type]")
	var/salvage_started = TICK_USAGE
	. = ..()
	KM_SLOW_INNER(salvage_started, "machine debris and deconstruction [type]")

/**
 * The one machinery break (damage.md §6), and the only writer of BROKEN: the integrity state (G8). Sets BROKEN,
 * then the parent publishes INTEGRITY_KEY_BROKEN, then emits machinery_broken. Returns TRUE if the machine was not
 * already broken. Subtypes with real behaviour call this first and act on the result; an override that only sets
 * flags is forbidden (tools/ci/check_breakpoints.sh).
 */
/obj/machinery/atom_break(damage_flag as num|text)
	var/flipped = set_broken_condition(TRUE) // publishes the broken condition
	..()
	if(!flipped)
		return FALSE
	PUBLISH(src, machinery_broken, damage_flag = damage_flag)
	return TRUE

/// The inverse of atom_break(), the other writer of BROKEN. Returns TRUE if the machine was broken.
/obj/machinery/atom_fix()
	var/flipped = set_broken_condition(FALSE) // publishes the broken condition
	..()
	return flipped ? TRUE : FALSE

/// The maintenance panel is open. Written only by the panel's ops (set_panel_open() from each machine's screwdriver op).
/obj/machinery/var/panel_open = FALSE as num // ALLOW(base_vars): the machine maintenance panel's tracked state, read by the panel ops and the maintenance requirements

/// Who is in the machine's sealed occupant slot `slot_id` (a /datum/relation_definition/slot/occupant), or null. The accessor requirements read: the slot
/// publishes OCCUPANT_KEY when someone gets in or out (code/datums/containment/occupant_slot.dm), so a cached menu follows it.
/obj/machinery/proc/slot_occupant(slot_id as text) as /atom/movable
	return slot_item(slot_id)

READS_AS(/obj/machinery/proc/slot_occupant, OCCUPANT_KEY)

/// The machine's maintenance panel is shut (a legacy machine panel, maintenance_flags; not a capability door): the requirement of an op
/// that must not reach into an open machine.
/obj/machinery/proc/maintenance_panel_shut(datum/act/op/A) /*returns: path*/
	return !panel_open ? null : MSG(interaction/maintenance_panel/opened)

/// The machine's maintenance panel is open (a legacy machine panel): an op that works on what is behind it.
/obj/machinery/proc/maintenance_panel_open(datum/act/op/A) /*returns: path*/
	return panel_open ? null : MSG(interaction/maintenance_panel/closed)
