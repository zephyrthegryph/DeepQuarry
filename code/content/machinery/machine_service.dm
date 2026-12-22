//
// The machine system (was SSmachines): gas wakes, the batched pump commit and
// the power step (M3: the power network itself runs in Rust, see code/modules/power/power_bridge.dm),
// run every MACHINE_SERVICE_INTERVAL by machine_step. It polls no machines: a machine's own work is an every(when = ...) that
// parks while the machine is not operable (started_work(), code/library/machine/started_work.dm). Pipenets live on SSair (LINDA).
//

SYSTEM_DEF(machines)
	name = "Machines"
	periodic_runlevels = RUNLEVEL_GAME | RUNLEVEL_POSTGAME
	/// Stage costs (EMA of each logical stage, all resumed slices combined) and their last run.
	var/cost_machinery     = 0 as num
	var/cost_powernets     = 0 as num
	var/last_cost_machinery = 0 as num
	var/last_cost_powernets = 0 as num
	/// Machine gas transfers accumulated since the last commit. Rust commits this flat set under
	/// one publication lock after the pipeline devices have calculated their requested flow.
	var/list/pending_pump_transfers = list() //: list(list(text = /datum|num|text))
	/// Cost and cardinality of the last atomic pump commit.
	var/last_pump_commit_ms = 0 as num
	/// Independent monotonic wall time and its excess over BYOND active time.
	/// This prevents an OS pause from being diagnosed as gas-transfer work.
	var/last_pump_commit_wall_ms = 0 as num
	var/last_pump_commit_suspended_ms = 0 as num
	var/last_pump_commit_operations = 0 as num
	var/last_pump_commit_turfs = 0 as num

	/// Machines a gas watch has woken since boot (note_gas_woken()).
	var/gas_woken_last = 0 as num

/// Boot: one power step, then a pump commit (SSair.Initialize calls this
/// where SSmachines used to initialize, before the atmos machinery setup).
/// SSair boots it by hand (kernel_boot_system()) at the top of its own initialize(): the machine step needs the map and
/// the pipenets, so it is not a node of the boot DAG.
/datum/system/machines/boots_in_dag()
	return FALSE

/datum/system/machines/initialize()
	process_power()
	flush_pump_transfers()
	log_world("Machine service initialized: [length(power_grids.ids())] power regions.")

/// Commit queued pump transfers and synchronize the power grid. Native events deliver storage readings.
/datum/system/machines/reactions()
	. = ..()
	. += work_every(MACHINE_SERVICE_INTERVAL, PROC_REF(machine_step), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)

/// Storage readings arrive from the native frame after settlement.
/datum/system/machines/proc/machine_step(dt as num) as num
	step_machines(FALSE)
	return STEP_DONE

/datum/system/machines/proc/step_machines(resumed as num) as num
	var/started = TICK_USAGE
	flush_pump_transfers()
	last_cost_machinery = TICK_USAGE_TO_MS(started)
	cost_machinery = KERNEL_AVERAGE(cost_machinery, last_cost_machinery)
	var/power_started = TICK_USAGE
	process_power()
	last_cost_powernets = TICK_USAGE_TO_MS(power_started)
	cost_powernets = KERNEL_AVERAGE(cost_powernets, last_cost_powernets)
	return TRUE

/datum/system/machines/proc/process_power() as null
	process_power_begin()
	process_power_finish()

/datum/system/machines/proc/process_power_begin() as null
	power_flush_areas()
	power_net_commit()
	var/list/changes /*: list(num) */ = power_net_updates(power_ack)
	var/end = length(changes) >= 3 ? changes[3] : 0
	if(!end || end < 3 || end > length(changes) || (end - 3) % 5 || (length(changes) - end) % 2)
		power_ack = 0
		log_world("Power ledger delivery invalid. Requesting full reconciliation.")
		return
	// Only a missed delivery or a fresh receiver needs a full removal pass.
	var/alist/absent = changes[2] ? power_grids.ids() : null
	for(var/i = 4, i <= end, i += 5)
		var/id = changes[i]
		if(!changes[i+1])
			power_grids.drop(id)
			continue
		if(absent)
			absent -= id
		var/datum/power_grid/grid = power_grids.lookup(id)
		if(grid)
			grid.apply_native_sample(changes.Copy(i+2, i+5))
	for(var/id in absent)
		if(id > 0)
			power_grids.drop(id)
	// Only newly watched identities without a mirror need to be hydrated.
	// A machine can also acquire a mirror through power_bind below.
	for(var/id in power_grids.watched_native_ids())
		if(!power_grids.lookup(id))
			var/list/sample /*: list(num) */ = power_net_region_read(id)
			if(sample)
				power_grid(id, sample)
				power_net_reconcile_members(id)
	for(var/i = end + 1, i <= length(changes), i += 2)
		power_net_assign(changes[i], changes[i+1])
	power_ack = changes[1]

/datum/system/machines/stat_entry(msg as text)
	. = "[..()]C:{MC:[round(last_cost_machinery,1)]/[round(cost_machinery,1)]|"
	. += "PN:[round(last_cost_powernets,1)]/[round(cost_powernets,1)]} "
	. += "PN:[length(power_grids.ids())]|"
	. += "GW:[gas_woken_last]"

/datum/system/machines/proc/flush_pump_transfers() as null
	if(!length(pending_pump_transfers))
		last_pump_commit_ms = 0
		last_pump_commit_wall_ms = 0
		last_pump_commit_suspended_ms = 0
		last_pump_commit_operations = 0
		last_pump_commit_turfs = 0
		return
	var/commit_started = TICK_USAGE
	var/commit_wall_timer = "machines-pump-commit"
	rustg_time_reset(commit_wall_timer)
	var/list/operations = list()
	for(var/list/transfer as anything in pending_pump_transfers)
		// List union silently removes repeated datum values. Many vents share one
		// pipenet, so append by index to preserve the fixed source/sink/moles tuples.
		var/operation_offset = length(operations)
		operations.len += 5
		// Pass stable arena IDs, not DM wrapper datums. Pipenet publication may
		// replace a member's wrapper while preserving its authoritative Rust mix;
		// resolving a private wrapper var inside the FFI made otherwise valid
		// queued transfers silently report zero.
		// Each id travels with the generation it was queued at, so a mixture freed or replaced
		// before the commit is refused (-1) instead of moving gas through whatever reused it.
		operations[operation_offset + 1] = transfer[2]
		operations[operation_offset + 2] = transfer[9]
		operations[operation_offset + 3] = transfer[3]
		operations[operation_offset + 4] = transfer[10]
		operations[operation_offset + 5] = transfer[4]
	var/list/actual_moles = atmos_batch_transfer(operations)
	var/list/touched_turfs /*: list(/turf/open = num) */ = list()
	for(var/i = 1 to length(pending_pump_transfers))
		var/list/transfer /*: list(text = /datum|num|text) */ = pending_pump_transfers[i]
		var/obj/machinery/atmospherics/M = handle_get(transfer[1])
		var/actual = (islist(actual_moles) && i <= length(actual_moles)) ? num_or_null(actual_moles[i]) : 0
		if(actual < 0)
			stack_trace("pump transfer for [M] named a gas mixture that was freed or replaced since it was queued")
			actual = 0
		if(!M || QDELETED(M))
			continue
		M.pump_transaction_committed(actual)
		if(actual < MINIMUM_MOLES_TO_PUMP)
			continue
		var/datum/gas_mixture/destination = handle_get(transfer[8])
		if(!destination)
			continue // the sink is gone: no power, flow or turf update for this entry
		var/source_moles = max(num_or_null(transfer[6]), MINIMUM_MOLES_TO_PUMP)
		M.set_last_flow_rate((actual / source_moles) * num_or_null(transfer[7]))
		var/power_draw = num_or_null(transfer[5]) * actual
		M.record_material_pumping(power_draw, destination, actual)
		M.set_last_power_draw(power_draw)
		M.use_power(power_draw)
		if(isturf(M.loc))
			var/turf/open/T = M.loc
			if(istype(T))
				touched_turfs[T] = TRUE
		gas_touched(destination)
	// Publication is atomic, so visuals and turf dependencies should observe it
	// atomically too. Multiple devices on one turf now cause one semantic update.
	for(var/turf/open/T as anything in touched_turfs)
		T.update_visuals()
		T.air_update_turf(FALSE, FALSE)
	last_pump_commit_operations = length(pending_pump_transfers)
	last_pump_commit_turfs = length(touched_turfs)
	last_pump_commit_ms = TICK_DELTA_TO_MS(TICK_USAGE - commit_started)
	last_pump_commit_wall_ms = rustg_time_milliseconds(commit_wall_timer)
	last_pump_commit_suspended_ms = max(last_pump_commit_wall_ms - last_pump_commit_ms, 0)
	pending_pump_transfers.Cut()

