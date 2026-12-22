/// Operating roles extend the existing pressure construction; they are only
/// present on devices with a motor and moving gas-working surfaces.
/// Pump devices declare the pump template; this upgrades a pressure device that
/// gains a drive at runtime. Its pressure-envelope overrides carry over, and the
/// drive train adds three sheets to its total.
/obj/machinery/proc/ensure_pump_materials(notify = TRUE as num) as null
	if(material_template == /datum/material_template/pump)
		return
	set_material_total(get_material_total() + 3 * SHEET_MATERIAL_AMOUNT)
	set_material_template(/datum/material_template/pump)
	if(notify)
		material_service_changed()

/obj/machinery/proc/material_pump_efficiency() as num
	var/datum/material/conductor = material_for_role(MATERIAL_ROLE_CONDUCTOR)
	var/datum/material/bearings = material_for_role(MATERIAL_ROLE_BEARINGS)
	var/datum/material/reference = get_material_by_name(MAT_COPPER)
	var/datum/material/steel = get_material_by_name(MAT_STEEL)
	var/electrical = conductor ? conductor.conductivity / max(reference.conductivity, 1) : 1
	var/mechanical = bearings ? (bearings.strength + bearings.toughness) / max(steel.strength + steel.toughness, 1) : 1
	return clamp(0.8 * sqrt(max(electrical * mechanical, 0)), 0.05, 0.95)

/obj/machinery/proc/material_pump_power(rated_power as num) as num
	if(isnull(rated_power))
		return null
	var/datum/material/conductor = material_for_role(MATERIAL_ROLE_CONDUCTOR)
	var/datum/material/working = material_for_role(MATERIAL_ROLE_WORKING)
	var/datum/material/copper = get_material_by_name(MAT_COPPER)
	var/datum/material/steel = get_material_by_name(MAT_STEEL)
	var/motor = conductor ? conductor.conductivity / max(copper.conductivity, 1) : 1
	var/impeller = working ? working.yield_strength() / max(steel.yield_strength(), 1) : 1
	var/datum/material_service/service = material_service_of(src)
	var/thermal = service ? clamp((0.95 - service.last_stress) / 0.15, 0, 1) : 1
	var/available = rated_power * clamp(min(motor, impeller), 0.1, 2.5) * thermal
	if(istype(src, /obj/machinery/portable_atmospherics/powered))
		var/obj/machinery/portable_atmospherics/powered/portable = src
		if(portable.use_cell && !portable.use_power)
			available = min(available, portable.cell ? max(0, portable.cell.material_available_output((available + portable.power_losses) * CELLRATE) / CELLRATE - portable.power_losses) : 0)
	return available

/obj/machinery/proc/material_service_work_rating() as num
	return 0

/obj/machinery/atmospherics/material_service_work_rating()
	return power_rating

/obj/machinery/portable_atmospherics/powered/proc/pay_material_pump_energy(pump_energy as num) as num
	var/paid = cell ? cell.use(max(pump_energy, power_losses) * CELLRATE) / CELLRATE : 0
	// Compression and its motor losses were accounted at the gas transfer.
	// The remaining idle-drive draw becomes heat, never additional gas work.
	var/datum/material_service/service = material_service_of(src)
	if(paid > pump_energy && service)
		service.record_work(paid - pump_energy, 0)
	return paid

/obj/machinery/proc/record_material_pumping(input_energy as num, datum/gas_mixture/destination, actual_moles as num) as null
	if(input_energy <= 0 || actual_moles <= 0)
		return
	var/useful = input_energy * material_pump_efficiency()
	var/rated = material_pump_power(material_service_work_rating())
	material_service_event(MATERIAL_EVENT_WORK, rated > 0 ? input_energy / rated : 0)
	var/turf/environment_turf = get_turf(src)
	var/datum/gas_mixture/environment = environment_turf ? environment_turf.return_air() : null
	for(var/datum/gas_mixture/air as anything in material_service_gases())
		material_observe_gases(air, environment)
	var/datum/material_service/service = material_service_of(src)
	if(!service)
		return
	// Transferring gas preserves its existing thermal energy, but compression
	// work is new energy supplied by the motor. Deposit useful shaft work into
	// the destination gas and motor losses into the shell so the complete
	// machine + gas ledger conserves exactly the power paid by the pump.
	heat_add(destination, useful, HEAT_SOURCE_DEVICE)
	service.record_work(input_energy, useful)
	service.delivered_moles += actual_moles
	service.last_delivery_pressure = destination.return_pressure()
	service.last_delivery_temperature = destination.return_temperature()

/datum/material_service
	var/delivered_moles = 0 as num
	var/last_delivery_pressure = 0 as num
	var/last_delivery_temperature = 0 as num
	var/last_work_time = 0 as num
	var/last_work_duration = 0 as num

/datum/material_service/proc/record_work(input_energy as num, useful_energy as num, elapsed = 1 as num) as null
	input_energy = max(input_energy, 0)
	useful_energy = clamp(useful_energy, 0, input_energy)
	input_joules += input_energy
	output_joules += useful_energy
	set_loss_joules(loss_joules + (input_energy - useful_energy))
	set_last_input_watts(input_energy / max(elapsed, 0.1))
	set_last_output_watts(useful_energy / max(elapsed, 0.1))
	STAMP(src, last_work_time, CLOCK_WORLD)
	last_work_duration = elapsed
	add_heat(input_energy - useful_energy)

/obj/machinery/atmospherics/binary/pump/material_service_rating()
	return max_pressure_setting

/obj/machinery/power/emitter
	var/material_output_setting = 1 as num
	var/material_cadence_setting = 1 as num
	var/material_stored_energy = 0 as num
	var/material_last_charge = 0 as num
	var/material_beam_joules = 0 as num

/obj/machinery/power/emitter/proc/emitter_efficiency() as num
	var/datum/material/element = material_for_role(MATERIAL_ROLE_EMITTER)
	var/datum/material/optics = material_for_role(MATERIAL_ROLE_OPTICAL)
	var/datum/material/reference = get_material_by_name(MAT_GLASS)
	if(!element || !optics)
		return 0.8
	var/factor = (element.quality() + optics.quality()) / max(reference.quality() * 2, 1)
	return clamp(0.8 * factor, 0.1, 0.97)

/obj/machinery/power/emitter/proc/emitter_output_limit() as num
	var/datum/material/element = material_for_role(MATERIAL_ROLE_EMITTER)
	var/datum/material/conductor = material_for_role(MATERIAL_ROLE_CONDUCTOR)
	var/datum/material/reference = get_material_by_name(MAT_GLASS)
	var/datum/material/copper = get_material_by_name(MAT_COPPER)
	var/optical_limit = element ? element.melting_point() / max(reference.melting_point(), 1) : 1
	var/electrical_limit = conductor ? conductor.conductivity / max(copper.conductivity, 1) : 1
	var/datum/material_service/service = material_service_of(src)
	var/thermal_limit = service ? clamp((0.95 - service.last_stress) / 0.15, 0, 1) : 1
	return clamp(min(optical_limit, electrical_limit), 0.1, 3) * thermal_limit

/obj/machinery/power/emitter/proc/charge_emitter() as null
	var/elapsed = !material_last_charge ? 0 : max(ELAPSED(src, material_last_charge, CLOCK_WORLD), 0) / 10
	STAMP(src, material_last_charge, CLOCK_WORLD)
	if(elapsed <= 0)
		return
	var/limit = emitter_output_limit()
	var/request = power_of(src).active * min(material_output_setting, limit) / emitter_efficiency()
	var/actual = draw_power(request)
	var/input_energy = actual * elapsed
	var/stored = min(input_energy, max(power_of(src).active * 10 - material_stored_energy, 0))
	material_stored_energy += stored
	// A live accelerator beam is intrinsically high-energy work, independent of
	// the concrete machine type or whether its component materials are standard.
	material_service_event(MATERIAL_EVENT_WORK, actual > 0 ? 1.25 : 0)
	var/datum/material_service/service = material_service_of(src)
	if(!service)
		return
	service.input_joules += input_energy
	service.set_loss_joules(service.loss_joules + (input_energy - stored))
	service.set_last_input_watts(actual)
	service.add_heat(input_energy - stored)
	if(limit < material_output_setting)
		service.set_limiting_role("Emitter temperature or installed electrical/optical parts")
	else
		service.set_limiting_role(null)
