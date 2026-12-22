// the power cell
// charge from 0 to 100%
// fits in APC to provide backup power

/// Power cell numbers (the id a cell shows in nanoUI lists).
SERIAL_DEF(power_cell, 1, FALSE)

/obj/item/cell
	material_template = /datum/material_template/cell
	material_total = 700
	name = "power cell"
	desc = "A rechargable electrochemical power cell."
	icon = 'icons/obj/power_cells.dmi' // swap to 'icons/obj/power_cells_.dmi' for new sprites. // Enable new sprites
	icon_state = "b_st"
	item_state = "cell"
	w_class = ITEMSIZE_NORMAL
	var/c_uid //: num
	var/charge = 1000 as num	// maximum charge on spawn
	var/maxcharge = 1000 as num
	var/rigged = 0 as num		// true if rigged to explode
	var/detonation_pending = FALSE as num
	var/minor_fault = 0 as num //If not 100% reliable, it will build up faults.
	var/charge_amount = 25 as num // How much power to give, if self_recharge is true.  The number is in absolute cell charge, as it gets divided by CELLRATE later.
	COOLDOWN_DECLARE(charge_cooldown) // A tracker for use in self-charging
	var/connector_type = "standard" as text //What connector sprite to use when in a cell charger, null if no connectors
	var/charge_delay = 0 as num  // How long it takes for the cell to start recharging after last use
	var/robot_durability = 50 as num
	/// Material-derived resistance to EMP charge loss, as a percentage.
	var/material_emp_resistance = 0 as num
	var/material_discharge_credit //: num|null
	var/material_discharge_updated = 0 as num
	/// Hysteretic physical state. A quenched conductor must cool meaningfully
	/// below its transition before it can carry enhanced output again.
	var/material_superconducting = FALSE as num
	var/material_quenched = FALSE as num
	var/material_feedback_cooldown = 0 as num


	/// Whether the cell draws its charge-level overlay.
	var/standard_overlays = TRUE as num

	/// gradual_charge(): the charge multiplier, whether it sparks, and whether a user must stay in
	/// reach, for the steps still left.
	var/tmp/gradual_multiplier = 0 as num
	var/tmp/gradual_sparks = FALSE as num
	var/tmp/gradual_needs_user = FALSE as num
	/// gradual_charge(): the user who must stay in reach (a relation view; cleared if they die).
	var/tmp/mob/living/gradual_user

/obj/item/cell
	/// If true, the cell recharges itself (recharge_step()).
	var/self_recharge = FALSE as num
	/// TRUE while a self-charging cell is below full: use() raises it, a step that finds the cell full drops it.
	var/tmp/recharging = TRUE as num
	/// gradual_charge(): one-second charge steps still to run.
	var/tmp/gradual_charge_left = 0 as num
	/// The charge overlay's step (0, 25, 50, 75 or 100): what the look reads, so a charge change that keeps the step redraws nothing. An APC's
	/// cell hears a charge report at every whole percent; drawing on each one redrew every seated cell about 8 times a second station-wide.
	var/tmp/charge_step = -1 as num
	/// Whether any charge is stored: what a machine that runs off this cell reads (a portable pump or scrubber draws its running look from it), so a
	/// cell that runs dry or is charged again redraws the machine and nothing else.
	var/tmp/charged = FALSE as num


// A self-charging cell steps every two seconds while it is below full; a gradual charge steps every second while it has steps left.
MSG_DEF_SELF(cell/needs_item, "needs an item")
MSG_DEF_SELF(cell/not_in_hand, "not in your hand")

CAPABILITIES(/obj/item/cell)
	configure(movable_motion(throw_range = 5, throw_speed = 3))
	configure(item_thrown(force = 5.0))
	configure(item_combat(force = 5.0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_COMPONENT, pickup = SFX_ITEMS_PICKUP_COMPONENT))
	op("inject_cell", inputs(item(/obj/item), menu()), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), needs(req(/obj/item, because = MSG(cell/needs_item)), req_adjacent(), req_capable()), then(PROC_REF(interaction_item)))
	op("electrovore_charge", inputs(in_hand(), menu()), needs(req(PROC_REF(electrovore_in_hand))), priority(OP_PRIORITY_DEFAULT - 1), stance(I_HELP), label("Charge with your body"), then(PROC_REF(electrovore_charge)))
	op("electrovore_drain", inputs(in_hand(), menu()), needs(req(PROC_REF(electrovore_in_hand))), priority(OP_PRIORITY_DEFAULT - 1), stance(I_HURT), label("Drain its charge"), then(PROC_REF(electrovore_drain)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(cell_emp_drain)))
	on_notice(/datum/notice/hit/explosion, then(PROC_REF(cell_blast_corrupt)))
	every(2 SECONDS, then(PROC_REF(recharge_step)), when = all_of(nameof(self_recharge), nameof(recharging)))
	every(1 SECOND, then(PROC_REF(gradual_charge_tick)), when = nameof(gradual_charge_left))
	setup(PROC_REF(update_charge_step))
	on_change(nameof(charge), ANY, then(PROC_REF(update_charge_step)))
	on_change(nameof(maxcharge), ANY, then(PROC_REF(update_charge_step)))
	ref_one(nameof(gradual_user))
	setup(PROC_REF(start_up))

/// Whether a fresh cell has anything for a material service to do at once: a custom assembly or an exothermic stock. A plain cell at its
/// surroundings' temperature would take its first sample, find nothing to track and retire (creating, sampling and destroying about five
/// milliseconds of service for each of the map's cells); it gets a service later, from the event that gives it a reason (heavy use, heat, a
/// monitoring tool), like any other assembly. Whether the surroundings differ is decided by material_service_ambient_check(): at map load the
/// turf's air is not set up yet (it reads 2.7 K), so a cell made while the world starts asks after the boot spread, when the air is real.
/obj/item/cell/proc/material_service_needed_at_start() as num
	if(material_assembly_view(src).custom)
		return TRUE
	var/datum/material/thermal = material_for_role(MATERIAL_ROLE_THERMAL) || primary_construction_material()
	if(thermal?.trait(MT_EXOTHERMIC) > 0)
		return TRUE
	if(!GLOB.cells_ambient_ready)
		LAZYINITLIST(GLOB.cells_awaiting_ambient)
		GLOB.cells_awaiting_ambient.Add(handle_of(src)) // a handle, not the cell: held until init completes, which is when the air is real (cells_ambient_checked())
		return FALSE
	return material_service_ambient_differs()

/// Whether the air around the cell is a different temperature from the cell (a fresh cell is at T20C).
/obj/item/cell/proc/material_service_ambient_differs() as num
	var/turf/location = get_turf(src)
	var/datum/gas_mixture/ambient = location?.return_air()
	var/ambient_temperature = ambient?.return_temperature() || T20C
	return abs(T20C - ambient_temperature) >= MATERIAL_THERMAL_RESOLUTION

/// Handles (handle_of) of the cells made while the world was initializing, waiting for their surroundings' air to be real.
GLOBAL_LIST_EMPTY(cells_awaiting_ambient) //: list(num|text)
/// Set once initialization is complete (cells_ambient_checked()): from then on a new cell reads its air at once.
GLOBAL_VAR_INIT(cells_ambient_ready, FALSE) //: num|null

/// Initialization is complete: every cell that waited gets a service when it sits in air of another temperature, and the list is let go.
/proc/cells_ambient_checked() as null
	GLOB.cells_ambient_ready = TRUE
	var/list/waiting = GLOB.cells_awaiting_ambient
	GLOB.cells_awaiting_ambient = list()
	var/started = 0
	for(var/handle in waiting)
		var/datum/referent = handle_get(handle)
		if(!istype(referent, /obj/item/cell))
			continue
		var/obj/item/cell/C = referent
		if(QDELETED(C) || material_service_of(C))
			continue
		if(C.material_service_ambient_differs())
			C.enable_material_service()
			started++
	log_world("MATERIAL SERVICE after boot: [length(waiting)] cell(s) checked, [started] started a service (the rest are at their air's temperature)")

/// Takes its blueprint's effects, starts its material service and gets its id.
/obj/item/cell/proc/start_up() as null
	// A cell's temperature and electrical phase are functional state even for
	// the standard construction. Unlike idle machine housings, cells therefore
	// always need a service datum; it sleeps dependency-driven when stable.
	BOOT_PHASE_BEGIN(bp_blueprint)
	apply_blueprint_effects()
	BOOT_PHASE_END(bp_blueprint, "cell start_up: blueprint effects", src)
	BOOT_PHASE_BEGIN(bp_service)
	if(material_service_needed_at_start())
		enable_material_service()
	BOOT_PHASE_END(bp_service, "cell start_up: material service check", src)
	c_uid = next_serial(power_cell)

/obj/item/cell/get_cell()
	return src

/// Self-recharge (while self_recharge holds). Full, it parks; use() starts it again after a discharge.
/obj/item/cell/proc/recharge_step(datum/act/timer/A) as null
	if(charge >= maxcharge)
		set_recharging(FALSE)
		return
	if(COOLDOWN_FINISHED(src, charge_cooldown))
		give(charge_amount)
		// TGMC Ammo HUD - Update the HUD every time we're called to recharge.
		if(istype(loc, /obj/item/gun/energy)) // Are we in a gun currently?
			var/obj/item/gun/energy/gun = loc
			var/atom/container_atom = gun.loc
			if(istype(container_atom, /mob/living))
				var/mob/living/user = container_atom
				user?.hud_used.update_ammo_hud(user, gun) // Update the HUD

/obj/item/cell/drain_power(drain_check as num, surge as num, power = 0 as num)

	if(drain_check)
		return 1

	if(charge <= 0)
		return 0

	var/cell_amt = power * CELLRATE

	return use(cell_amt) / CELLRATE

/// The look: the charge-level overlay, a quarter step of the stored charge (charge_step).
/obj/item/cell/draw(datum/look/look)
	..()
	if(standard_overlays)
		look.overlay("[initial(icon_state)]_[charge_step]")

/// Keeps charge_step on the quarter step of the stored charge (it changes, and the cell redraws, only when the step does) and charged on whether any is stored.
/obj/item/cell/proc/update_charge_step(datum/act/A = null) as null
	var/step = clamp(round(percent() * 4 / 100, 1), 0, 4) * 25
	if(step != charge_step)
		set_charge_step(step)
	if((charge > 0) != charged)
		set_charged(charge > 0)

/obj/item/cell/proc/percent() as num		// return % charge of cell
	var/charge_percent = 0
	if(maxcharge > 0)
		charge_percent = 100.0 * charge / maxcharge
	return charge_percent

/obj/item/cell/proc/fully_charged() as num
	return (charge == maxcharge)

/// Whether the stored charge alone reaches `amount`: a pure read for an indicator (a look). A use asks check_charge(), which also settles the
/// material delivery losses and the discharge credit.
/obj/item/cell/proc/charge_reaches(amount as num) as num
	return amount >= 0 && charge >= amount

// checks if the power cell is able to provide the specified amount of charge
/obj/item/cell/proc/check_charge(amount as num) as num
	refresh_material_discharge()
	return amount >= 0 && charge >= amount / material_delivery_efficiency(amount) && material_discharge_credit >= amount

/obj/item/cell/proc/refresh_material_discharge() as null
	if(isnull(material_discharge_credit))
		material_discharge_credit = material_discharge_limit
	else
		material_discharge_credit = min(material_discharge_limit, material_discharge_credit + max(world.time - material_discharge_updated, 0) / 10 * material_discharge_limit)
	STAMP(src, material_discharge_updated, CLOCK_WORLD)

/obj/item/cell/proc/material_delivery_efficiency(amount as num) as num
	var/temperature = material_service_of(src)?.temperature() || T20C
	var/current = max(amount / CELLRATE, 0) / MATERIAL_SERVICE_NOMINAL_VOLTAGE
	var/resistance = construction_electrical_resistance(0.1, MATERIAL_CABLE_REFERENCE_AREA, temperature, current / MATERIAL_CABLE_REFERENCE_AREA) || 0
	return 1 / (1 + resistance * current / MATERIAL_SERVICE_NOMINAL_VOLTAGE)

/// Refresh the conductor phase from actual assembly temperature. No predictive
/// UI is involved: the state is discovered through device performance and the
/// physical quench/recovery cues emitted here.
/obj/item/cell/proc/update_superconducting_state(requested_output = 0 as num) as num
	var/datum/material/conductor = material_for_role(MATERIAL_ROLE_CONDUCTOR)
	var/datum/material_service/service = material_service_of(src)
	if(!conductor?.critical_temperature() || !service)
		material_superconducting = FALSE
		material_quenched = FALSE
		return FALSE
	var/temperature = service.temperature()
	var/current_density = max(requested_output / CELLRATE, 0) / MATERIAL_SERVICE_NOMINAL_VOLTAGE / MATERIAL_CABLE_REFERENCE_AREA
	var/within_current = current_density <= conductor.critical_current_density()
	if(material_quenched)
		if(temperature <= conductor.critical_temperature() - MATERIAL_SUPERCONDUCTING_RECOVERY_MARGIN)
			material_quenched = FALSE
			material_superconducting = within_current
			material_phase_feedback(FALSE)
		else
			material_superconducting = FALSE
		return material_superconducting
	var/was_superconducting = material_superconducting
	material_superconducting = temperature < conductor.critical_temperature() && within_current
	if(was_superconducting && !material_superconducting)
		material_quenched = TRUE
		material_phase_feedback(TRUE)
	return material_superconducting

/obj/item/cell/proc/material_phase_feedback(quenching as num) as null
	if(!COOLDOWN_FINISHED(src, material_feedback_cooldown))
		return
	COOLDOWN_START(src, material_feedback_cooldown, 2 SECONDS)
	var/atom/device = isobj(loc) ? loc : src
	if(quenching)
		device.visible_message(span_warning("[device] snaps with a harsh electrical crack as frost flashes from its casing!"))
		play_sfx(device, SFX_EFFECTS_SPARKS4, volume = 55)
	else
		device.visible_message(span_notice("Condensation creeps across [device] as its electrical hum becomes suddenly clean."))

/// Return the strongest output envelope this cell can physically support for
/// one action. Ordinary cells always return 1; superconductors automatically
/// use available current and charge without a player-facing mode switch.
/obj/item/cell/proc/material_output_envelope(base_cost as num, device_limit = MATERIAL_SUPERCONDUCTING_MAX_OUTPUT as num) as num
	if(base_cost <= 0 || device_limit <= 1 || !update_superconducting_state(base_cost))
		return 1
	var/datum/material/conductor = material_for_role(MATERIAL_ROLE_CONDUCTOR)
	var/current_limited_cost = conductor.critical_current_density() * MATERIAL_CABLE_REFERENCE_AREA * MATERIAL_SERVICE_NOMINAL_VOLTAGE * CELLRATE
	var/available_cost = min(material_available_output(base_cost * device_limit), current_limited_cost)
	return clamp(available_cost / base_cost, 1, device_limit)

/// Enhanced devices convert a small part of their additional work into heat in
/// the complete cell assembly. This is not conductor resistance; contacts,
/// electrodes, and the powered device itself still produce heat.
/obj/item/cell/proc/material_record_enhanced_output(base_cost as num, multiplier as num) as null
	var/datum/material_service/service = material_service_of(src)
	if(multiplier <= 1 || !service)
		return
	service.add_heat((base_cost * (multiplier - 1) / CELLRATE) * MATERIAL_SUPERCONDUCTING_OVERDRIVE_HEAT)
	var/datum/material/conductor = material_for_role(MATERIAL_ROLE_CONDUCTOR)
	if(conductor?.critical_temperature() && service.temperature() >= conductor.critical_temperature())
		material_superconducting = FALSE
		material_quenched = TRUE
		material_phase_feedback(TRUE)

/// A deliberately fabricated heat-pump layer spends stored power to move the
/// cell's operating heat into its surroundings. This is the physical consumer
/// for cryogenic/thermoelectric composites: it can hold a conductor below its
/// critical temperature, while the insulation layer controls heat leaking back.
/obj/item/cell/proc/run_material_heat_pump(delivered_charge as num) as num
	var/datum/material_service/service = material_service_of(src)
	if(delivered_charge <= 0 || !service)
		return 0
	var/datum/material/thermal = material_for_role(MATERIAL_ROLE_THERMAL)
	var/datum/material/conductor = material_for_role(MATERIAL_ROLE_CONDUCTOR)
	// The pump is the thermoelectric trait run backwards: the same coupling of heat and charge.
	var/heat_pump_coefficient = (thermal?.trait(MT_THERMOELECTRIC) || 0) / 100
	if(!heat_pump_coefficient || !conductor?.critical_temperature())
		return 0
	var/target_temperature = conductor.critical_temperature() - MATERIAL_SUPERCONDUCTING_RECOVERY_MARGIN
	if(service.temperature() <= target_temperature)
		return 0
	var/available_cooling = (service.temperature() - target_temperature) * service.thermal_mass()
	var/requested_cooling = min(available_cooling, delivered_charge / CELLRATE * heat_pump_coefficient * 6)
	var/work_joules = requested_cooling / max(heat_pump_coefficient, 0.1)
	var/work_charge = min(charge, work_joules * CELLRATE)
	var/moved_heat = work_charge / CELLRATE * heat_pump_coefficient
	if(moved_heat <= 0)
		return 0
	set_charge(charge - work_charge)
	// The pump moves the cell's heat into its surroundings, and its work ends there as heat too.
	var/turf/location = get_turf(src)
	var/datum/gas_mixture/ambient = location?.return_air()
	if(ambient)
		heat_move(HEAT_STORE(service.heat_store), ambient, moved_heat)
		heat_add(ambient, work_charge / CELLRATE, HEAT_SOURCE_DEVICE)
	else
		service.add_heat(-moved_heat, HEAT_SOURCE_MATERIAL)
	service.input_joules += work_charge / CELLRATE
	service.set_loss_joules(service.loss_joules + (work_charge / CELLRATE))
	return moved_heat

/// A conservative preflight budget for consumers that perform physical work
/// before debiting the cell. Repeated callers share the same discharge credit.
/obj/item/cell/proc/material_available_output(requested as num) as num
	refresh_material_discharge()
	requested = max(0, min(requested, material_discharge_credit))
	return min(requested, charge * material_delivery_efficiency(requested))

// Returns how much charge is missing from the cell, useful to make sure not overdraw from the grid when recharging.
/obj/item/cell/proc/amount_missing() as num
	return max(maxcharge - charge, 0)

// use power from a cell, returns the amount actually used. `seconds`: the draw was a steady load over that long,
// settled in one batch (an emergency light's discharge): its rate, not its total, is what the cell's discharge
// limit, efficiency and heating see.
/obj/item/cell/proc/use(amount as num, seconds = 0 as num) as num
	if(rigged && amount > 0)
		explode()
		return 0
	refresh_material_discharge()
	var/span = seconds > 1 ? seconds : 1
	if(amount > 0)
		material_service_event(MATERIAL_EVENT_ELECTRICAL, amount / span / max(material_discharge_limit, 1))
	material_service_of(src)?.advance()
	if(QDELETED(src))
		return 0
	amount = material_cell_use_cost(amount)
	amount = clamp(amount, 0, span > 1 ? material_discharge_limit * span : material_discharge_credit)
	var/efficiency = material_delivery_efficiency(amount / span)
	var/requested_output = min(charge * efficiency, amount)
	var/debited = requested_output / efficiency
	var/charge_before = charge
	set_charge(max(0, min(charge - requested_output, charge - debited)))
	// BYOND uses single-precision numbers. Account the represented change in
	// stored charge, not a pre-rounding estimate of that change.
	debited = charge_before - charge
	if(debited < requested_output)
		// Pay a representable charge step rather than reporting an affordable
		// fractional action as failed after already debiting the cell. Any
		// rounding surplus is included in the actual waste-heat accounting.
		set_charge(max(0, charge - max(charge_before * MATERIAL_CHARGE_FLOAT_EPSILON, MATERIAL_CHARGE_FLOAT_EPSILON)))
		debited = charge_before - charge
	var/used = min(requested_output, debited)
	if(span <= 1)
		material_discharge_credit -= used
	var/datum/material_service/service = material_service_of(src)
	if(service)
		service.input_joules += debited / CELLRATE
		service.output_joules += used / CELLRATE
		service.set_loss_joules(service.loss_joules + ((debited - used) / CELLRATE))
		service.add_heat((debited - used) / CELLRATE)
		run_material_heat_pump(used)
	update_superconducting_state(amount / span)
	COOLDOWN_START(src, charge_cooldown, charge_delay)
	if(used && self_recharge)
		set_recharging(TRUE) // the self-charge parks itself once full; a discharge starts it again
	return used

// Checks if the specified amount can be provided. If it can, it removes the amount
// from the cell and returns 1. Otherwise does nothing and returns 0.
/obj/item/cell/proc/checked_use(amount as num) as num
	if(!check_charge(amount))
		return 0
	return use(amount) >= amount

// recharge the cell
/obj/item/cell/proc/give(amount as num) as num
	if(rigged && amount > 0)
		explode()
		return 0

	var/amount_used = clamp(amount, 0, maxcharge - charge)
	set_charge(charge + amount_used)
	return amount_used

/// Recharges the cell over time. 100 per second multiplied by the multiplier, `iterations` times
/// (the first step now, the rest by gradual_charge_step() every second).
/obj/item/cell/proc/gradual_charge(iterations as num, multiplier as num, sparks as num, mob/living/user) as null
	if(!multiplier || iterations <= 0)
		return
	gradual_multiplier = multiplier
	gradual_sparks = sparks
	gradual_needs_user = !isnull(user)
	if(user)
		rel_set(src, nameof(gradual_user), user)
	else
		rel_clear(src, nameof(gradual_user))
	set_gradual_charge_left(iterations)
	gradual_charge_step()

/// The gradual charge's clock: one step a second while steps are left.
/obj/item/cell/proc/gradual_charge_tick(datum/act/timer/A) as null
	gradual_charge_step()

/// One gradual_charge() step; ends when the steps run out or the user wanders off.
/obj/item/cell/proc/gradual_charge_step() as null
	if(gradual_charge_left <= 0)
		return
	var/charged_object = src
	if(gradual_needs_user) //If we have a user, time to check to make sure they're adjacent/holding us!
		var/mob/living/user = gradual_user
		if(!user)
			set_gradual_charge_left(0)
			return
		if(istype(loc, /obj/machinery/power/apc)) //We're in an APC!
			charged_object = loc
		if(loc != user && !(user in exterior_orange(1,charged_object))) //If we have a user fed to us, they need to hold us or be in range of us.
			if(loc.loc && loc.loc != user) //Are we inside of something the user is holding?
				set_gradual_charge_left(0)
				return
	set_charge(min(charge + 100 * gradual_multiplier, maxcharge))
	if(gradual_sparks)
		var/T = get_turf(src)
		new /obj/effect/effect/sparks(T)
	set_gradual_charge_left(gradual_charge_left - 1)

/obj/item/cell/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += "It has a power rating of [maxcharge]."
		. += "The charge meter reads [round(src.percent() )]%."

/obj/item/cell/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(isrobot(M))
		var/mob/living/silicon/robot/target = M
		if(target.opened)
			return ITEM_INTERACT_SUCCESS
	..()



/// Old attackby.
/obj/item/cell/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W, /obj/item/reagent_containers/syringe))
		var/obj/item/reagent_containers/syringe/S = W

		to_chat(user, "You inject the solution into the power cell.")

		if(S.reagents.has_reagent(REAGENT_ID_PHORON, 5))

			rigged = 1

			log_admin("LOG: [user.name] ([user.ckey]) injected a power cell with phoron, rigging it to explode.")
			message_admins("LOG: [user.name] ([user.ckey]) injected a power cell with phoron, rigging it to explode.")

		S.reagents.clear_reagents()
	return OP_PASS

/obj/item/cell/proc/explode() as null
	// use() and give() can both be reached before qdel drains.  Make detonation
	// idempotent so one rigged cell contributes exactly one blast to an epoch.
	if(QDELETED(src) || detonation_pending)
		return
	var/turf/T = get_turf(src.loc)
/*
 * 1000-cell	explosion(T, -1, 0, 1, 1)
 * 2500-cell	explosion(T, -1, 0, 1, 1)
 * 10000-cell	explosion(T, -1, 1, 3, 3)
 * 15000-cell	explosion(T, -1, 2, 4, 4)
 * */
	if (charge==0)
		return
	detonation_pending = TRUE
	var/devastation_range = -1 //round(charge/11000)
	var/heavy_impact_range = round(sqrt(charge)/60)
	var/light_impact_range = round(sqrt(charge)/30)
	var/flash_range = light_impact_range
	if (light_impact_range==0)
		detonation_pending = FALSE
		rigged = 0
		corrupt()
		return

	log_admin("LOG: Rigged power cell explosion at [COORD(T)], charge [charge]/[maxcharge], holder [loc?.type], last touched by [forensic_data?.get_lastprint()]")
	message_admins("LOG: Rigged power cell explosion at [COORD(T)], charge [charge]/[maxcharge], holder [loc?.type], last touched by [forensic_data?.get_lastprint()]")

	// Clear the trigger before queueing.  Destruction callbacks and machinery
	// shutdown may attempt another draw while the explosion is pending.
	rigged = FALSE
	set_charge(0)
	explosion(T, devastation_range, heavy_impact_range, light_impact_range, flash_range)

	consume(src)

/obj/item/cell/proc/corrupt() as null
	set_charge(charge / 2)
	set_maxcharge(maxcharge / 2)
	if (prob(10))
		rigged = 1 //broken batterys are dangerous



/// A pulse drains charge, less the material's EMP resistance.
/obj/item/cell/proc/cell_emp_drain(datum/notice/hit/emp/A) as null
	var/datum/notice/hit/emp/N = A
	var/datum/damage_packet/packet = N.packet
	set_charge(max(0, charge - (charge / packet.severity) * (1 - material_emp_resistance / 100)))



/// A cell that survives a blast can come out of it corrupted.
/obj/item/cell/proc/cell_blast_corrupt(datum/notice/hit/explosion/A) as null
	var/datum/notice/hit/explosion/N = A
	var/datum/damage_packet/packet = N.packet
	if(prob(50 / packet.severity))
		corrupt()

/obj/item/cell/proc/get_electrocute_damage() as num
	//1kW = 5
	//10kW = 24
	//100kW = 45
	//250kW = 53
	//1MW = 66
	//10MW = 88
	//100MW = 110
	//1GW = 132
	if(charge >= 1000)
		var/damage = log(1.1,charge)
		damage = damage - (log(1.1,damage)*1.5)
		return round(damage)
	else
		return 0

/// Immediate admission samples the real hand getters, including robot virtual hands; these effects never suspend.
/obj/item/cell/proc/electrovore_in_hand(datum/act/op/A) /*returns: path*/
	return (A.actor && (read_once(A.actor.get_active_hand()) == src || read_once(A.actor.get_inactive_hand()) == src)) ? null : MSG(cell/not_in_hand)
