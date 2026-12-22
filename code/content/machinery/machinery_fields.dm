// Core machine state as declared fields (doc/rewrite/systems.md §2).
//
// Every write goes through the generated setter (set_on(), set_locked(), set_stat(), ...), which
// publishes the var's key only on a real change; the tracked lint rejects direct writes. operable() is the one
// reader for "powered and working".

// on: instance storage belongs to the machine families that use it.
/obj/machinery/access_button/var/on = FALSE as num
/obj/machinery/air_sensor/var/on = FALSE as num
/obj/machinery/airlock_sensor/var/on = FALSE as num
/obj/machinery/cablelayer/var/on = FALSE as num
/obj/machinery/embedded_controller/var/on = FALSE as num
/obj/machinery/exonet_node/var/on = FALSE as num
/obj/machinery/floodlight/var/on = FALSE as num
/obj/machinery/floor_light/var/on = FALSE as num|null
/obj/machinery/floorlayer/var/on = FALSE as num
/obj/machinery/igniter/var/on = FALSE as num
/obj/machinery/ion_engine/var/on = FALSE as num
/obj/machinery/light/var/on = FALSE as num
/obj/machinery/light_switch/var/on = FALSE as num
/obj/machinery/magnetic_module/var/on = FALSE as num
/obj/machinery/mech_sensor/var/on = FALSE as num
/obj/machinery/pda_multicaster/var/on = FALSE as num
/obj/machinery/pipelayer/var/on = FALSE as num
/obj/machinery/pump/var/on = FALSE as num
/obj/machinery/shower/var/on = FALSE as num
/obj/machinery/atmospherics/portables_connector/var/on = FALSE as num
/obj/machinery/gravity_generator/main/var/on = FALSE as num
/obj/machinery/portable_atmospherics/powered/var/on = FALSE as num
/obj/machinery/power/breakerbox/var/on = FALSE as num
/obj/machinery/power/thermoregulator/var/on = FALSE as num
// active: instance storage belongs to the machine families that use it.
/obj/machinery/botany/var/active = FALSE as num
/obj/machinery/button/var/active = FALSE as num
/obj/machinery/field_generator/var/active = FALSE as num
/obj/machinery/giga_drill/var/active = FALSE as num
/obj/machinery/keycard_auth/var/active = FALSE as num
/obj/machinery/message_server/var/active = FALSE as num
/obj/machinery/particle_accelerator/var/active = FALSE as num
/obj/machinery/pointdefense/var/active = FALSE as num
/obj/machinery/shield_capacitor/var/active = FALSE as num
/obj/machinery/shield_gen/var/active = FALSE as num
/obj/machinery/shieldgen/var/active = FALSE as num
/obj/machinery/shieldwall/var/active = FALSE as num
/obj/machinery/shieldwallgen/var/active = FALSE as num
/obj/machinery/suit_cycler/var/active = FALSE as num
/obj/machinery/vending/var/active = FALSE as num
/obj/machinery/computer/HolodeckControl/var/active = FALSE as num
/obj/machinery/mineral/processing_unit/var/active = FALSE as num
/obj/machinery/mining/drill/var/active = FALSE as num
/obj/machinery/power/emitter/var/active = FALSE as num
/obj/machinery/power/hydromagnetic_trap/var/active = FALSE as num
/obj/machinery/power/port_gen/var/active = FALSE as num
/obj/machinery/power/rad_collector/var/active = FALSE as num
/obj/machinery/power/singularity_beacon/var/active = FALSE as num
/obj/machinery/door/airlock/uranium/var/active = FALSE as num|null
// mode: instance storage belongs to the machine families that use it.
/obj/machinery/ai_status_display/var/mode = 0 as num
/obj/machinery/alarm/var/mode = 0 as num
/obj/machinery/chem_master/var/mode = 0 as num
/obj/machinery/disposal/var/mode = 0 as num
/obj/machinery/iv_drip/var/mode = 0 as num
/obj/machinery/status_display/var/mode = 0 as num
/obj/machinery/computer/card/var/mode = 0 as num
/obj/machinery/computer/cryopod/var/mode = 0 //: num|text|null
/obj/machinery/computer/guestpass/var/mode = 0 as num
/obj/machinery/power/thermoregulator/var/mode = 0 as num
/obj/machinery/power/smes/batteryrack/var/mode = 0 as num
// locked: instance storage belongs to the machine families that use it.
/obj/machinery/ai_slipper/var/locked = FALSE as num
/obj/machinery/bodyscanner/var/locked = FALSE //: num|null
/obj/machinery/clonepod/var/locked = FALSE as num
/obj/machinery/dna_scannernew/var/locked = FALSE as num
/obj/machinery/navbeacon/var/locked = FALSE as num
/obj/machinery/shield_capacitor/var/locked = FALSE as num
/obj/machinery/shield_gen/var/locked = FALSE as num
/obj/machinery/shieldgen/var/locked = FALSE as num
/obj/machinery/shieldwallgen/var/locked = FALSE as num
/obj/machinery/smartfridge/var/locked = FALSE as num
/obj/machinery/suit_cycler/var/locked = FALSE as num
/obj/machinery/suspension_gen/var/locked = FALSE as num
/obj/machinery/computer/rdconsole_tg/var/locked = FALSE as num
/obj/machinery/deployable/barrier/var/locked = FALSE as num
/obj/machinery/door/unpowered/var/locked = FALSE as num

/// Machine conditions are stats held by sources (code/contracts/ids/stats.dm):
///   has_power      false while the area's channel is dark (area_gives_equip() and its siblings: the grid's reading) or SRC_GRID holds it (set_grid_power(), a shim)
///   intact         false while SRC_DAMAGE holds it (atom_break() until atom_fix())
///   in_maintenance true while SRC_MAINTENANCE holds it (an open service hatch: set_maintenance())
///   switched_on    false while SRC_SWITCH holds it (the machine's own switch: set_switched_on())
/// and a pulse is a timed SRC_EMP hold on STAT_OPERABLE (emp_disable()). STAT_OPERABLE is the machine working. The named readers below say each in
/// one word. There is no `stat` var on a machine: watchers use on_change(STAT_OPERABLE) and the "stat" key is only what the conditions publish.

READS_AS(/obj/machinery/proc/power_lost, MACHINE_KEY_STAT)
/obj/machinery/proc/power_lost() as num
	return !stat_value(src, STAT_HAS_POWER)

READS_AS(/obj/machinery/proc/broken_now, MACHINE_KEY_STAT)
/obj/machinery/proc/broken_now() as num
	return !stat_value(src, STAT_INTACT)

READS_AS(/obj/machinery/proc/under_maintenance, MACHINE_KEY_STAT)
/obj/machinery/proc/under_maintenance() as num
	return !!stat_value(src, STAT_IN_MAINTENANCE)

READS_AS(/obj/machinery/proc/switched_off, MACHINE_KEY_STAT)
/obj/machinery/proc/switched_off() as num
	return !stat_value(src, STAT_SWITCHED_ON)

/// A pulse is holding it down now.
READS_AS(/obj/machinery/proc/emp_held, MACHINE_KEY_STAT)
/obj/machinery/proc/emp_held() as num
	return emp_disabled(src)

/// Anything wrong at all: no power, broken, in maintenance, switched off or pulsed.
READS_AS(/obj/machinery/proc/has_condition, MACHINE_KEY_STAT)
/obj/machinery/proc/has_condition() as num
	return power_lost() || broken_now() || under_maintenance() || switched_off() || emp_held()

/// Whether `condition` (a condition stat) is in force now: has_power, intact and switched_on are in force while false, in_maintenance while true.
/obj/machinery/proc/condition_in_force(condition as num) as num
	if(condition == STAT_IN_MAINTENANCE)
		return !!stat_value(src, condition)
	return !stat_value(src, condition)

/// Places or releases `source`'s hold on `condition` (a condition stat) and tells the watchers. `held` is the condition being in force. TRUE when it changed.
/obj/machinery/proc/condition_hold(condition as num, source /*: num|text|/datum */, held as num) as num
	var/was = condition_in_force(condition)
	if(held)
		hold(src, condition, (condition == STAT_IN_MAINTENANCE) ? TRUE : FALSE, source)
	else
		release(src, condition, source)
	var/now = condition_in_force(condition)
	if(was == now)
		return FALSE
	condition_announce()
	return TRUE

/// Tells the watchers a condition changed: the publish of the stat key, and the stat layer's recompute of what reads it. A draw or a window reads a
/// condition through an accessor (power_lost(), operable(), broken_now()) that no derived read binds to the key, so every output of the machine re-derives.
/obj/machinery/proc/condition_announce() as null
	PUBLISH_CHANGE(src, MACHINE_KEY_STAT)
	state_changed(src)

/// COMPATIBILITY SHIM (tests, the benchmark's old path): forces a machine's power by hand. The grid does not write has_power: it is the area's channel
/// read (area_gives_equip() and its siblings, machinery_power.dm). Forcing it dark is a SRC_GRID hold; forcing it on a machine whose area is dark is a SRC_GRID override of the stat.
/// TRUE when the machine's power changed.
/obj/machinery/proc/set_grid_power(powered as num) as num
	var/was = power_lost()
	if(powered)
		condition_hold(STAT_HAS_POWER, SRC_GRID, FALSE)
		if(power_lost())
			hold_override(src, STAT_HAS_POWER, TRUE, SRC_GRID)
	else
		release(src, STAT_HAS_POWER, SRC_GRID)
		condition_hold(STAT_HAS_POWER, SRC_GRID, TRUE)
	var/flipped = was != power_lost()
	if(flipped)
		condition_announce()
	return flipped

/// The machine is broken (atom_break()) or mended (atom_fix()). TRUE when it changed.
/obj/machinery/proc/set_broken_condition(broken as num) as num
	return condition_hold(STAT_INTACT, SRC_DAMAGE, broken)

/// The service hatch is open (the machine is under maintenance) or shut. TRUE when it changed.
/obj/machinery/proc/set_maintenance(maintaining as num) as num
	return condition_hold(STAT_IN_MAINTENANCE, SRC_MAINTENANCE, maintaining)

/// The machine's own switch: on or off. TRUE when it changed.
/obj/machinery/proc/set_switched_on(on_now as num) as num
	return condition_hold(STAT_SWITCHED_ON, SRC_SWITCH, !on_now)

/// Powered and working: powered, whole, not in maintenance, and no pulse holding it down.
/// interact_offline is deliberately not folded in: it is a UI-reach rule (tgui_status,
/// CanUseTopic), not "the machine works".
READS_AS(/obj/machinery/proc/operable, MACHINE_KEY_STAT)
/obj/machinery/proc/operable() as num
	return !!stat_value(src, STAT_OPERABLE)

/// Vehicles keep their own condition bits (BROKEN, ...), same API as machines.
/obj/vehicle/var/stat = 0 as num

/obj/vehicle/proc/stat_add(bits as num) as num
	return set_stat(stat | bits)

/obj/vehicle/proc/stat_remove(bits as num) as num
	return set_stat(stat & ~bits)

/obj/vehicle/proc/has_stat(bits as num) as num
	return (stat & bits) ? TRUE : FALSE

/// TRUE: a machine in high gear (the mining and conveyor lines read it; their work runs at the same interval either way).
/obj/machinery/proc/high_gear_enabled() as num
	return FALSE

/obj/machinery/mineral/var/speed_process = FALSE as num

/obj/machinery/mineral/high_gear_enabled()
	return speed_process

/obj/machinery/conveyor/var/speed_process = FALSE as num

/obj/machinery/conveyor/high_gear_enabled()
	return speed_process




/// Both native emag keys and the legacy generic bit are genuine subversion storage.
/obj/machinery/proc/emagged(datum/act/eval/A = null) as num
	return is_emagged(src)

/obj/machinery/proc/set_emagged(value as num) as num
	value = !!value
	if(emagged() == value)
		return FALSE
	if(cap_of(src, CAP_EMAG))
		key_set(src, EMAG_EMAGGED, value)
		if(!value)
			cap_set(src, CAP_EMAGGED, FALSE)
	else
		cap_set(src, CAP_EMAGGED, value)
	tracked_changed(src, "emagged")
	return TRUE
SETTER(/obj/machinery, emagged)

/obj/machinery/computer/cryopod/proc/set_mode(value as num|text) as num
	if(TRACKED_UNCHANGED(mode, value))
		return FALSE
	mode = value
	tracked_changed(src, nameof(mode))
	return TRUE
SETTER(/obj/machinery/computer/cryopod, mode)
