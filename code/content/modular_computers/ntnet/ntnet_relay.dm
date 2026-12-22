// Relays don't handle any actual communication. Global NTNet datum does that, relays only tell the datum if it should or shouldn't work.
/obj/machinery/ntnet_relay
	name = "NTNet Quantum Relay"
	desc = "A very complex router and transmitter capable of connecting electronic devices together. Looks fragile."
	use_power = USE_POWER_ACTIVE
	icon_state = "ntnet"
	anchored = TRUE
	density = TRUE
	var/tmp/datum/ntnet/NTNet_static	// This is mostly for backwards reference and to allow varedit modifications from ingame.
	var/enabled = 1 as num				// Set to 0 if the relay was turned off
	var/dos_failure = 0 as num			// Set to 1 if the relay failed due to (D)DoS attack
	var/list/dos_sources /* DoS programs attacking us (a relation list) */ //: list(/datum/computer_file/program)

	// Denial of Service attack variables
	var/dos_overload = 0 as num		// Amount of DoS "packets" in this relay's buffer
	var/dos_capacity = 500 as num		// Amount of DoS "packets" in buffer required to crash the relay
	var/dos_dissipate = 1 as num		// Amount of DoS "packets" dissipated over time.

	var/datum/looping_sound/tcomms/soundloop
	var/noisy = TRUE as num

CAPABILITIES(/obj/machinery/ntnet_relay)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/ntnet_relay), maintenance_flags = MACHINE_MAINT_STANDARD))
	setup(PROC_REF(register_initial_relay))
	configure(uses_power(active = 20000, idle = 100))
	started_work(step = PROC_REF(work_step), starts = PROC_REF(step_start_condition))
	owns_one(nameof(soundloop), /datum/looping_sound/tcomms, starts = pick_one(list(/datum/looping_sound/tcomms = 50, /datum/looping_sound/tcomms/two = 30, /datum/looping_sound/tcomms/three = 9, /datum/looping_sound/tcomms/four = 36))) // most hum the first midloop, the rest one of three others
	interface("NTNetRelay")
	ui_shape(enabled = bool(), dos_capacity = int(), dos_overload = int(), dos_crashed = bool())
	without("ui_open")
	op("restart", ui_act("restart"), then(PROC_REF(ui_act_restart)))
	op("toggle", ui_act("toggle"), then(PROC_REF(ui_act_toggle)))
	op("purge", ui_act("purge"), then(PROC_REF(ui_act_purge)))
	ref_many(nameof(dos_sources))

// TODO: Implement more logic here. For now it's only a placeholder.
/obj/machinery/ntnet_relay/operable(additional_flags = 0 as num)
	if(!..())
		return 0
	if(dos_failure)
		return 0
	if(!enabled)
		return 0
	return 1


/obj/machinery/ntnet_relay/draw(datum/look/look)
	..()
	// enabled and dos_failure are read here as well as in operable(): the draw plan follows what the draw itself names
	if(enabled && !dos_failure && operable())
		look.state(initial(icon_state))
	else
		look.state("[initial(icon_state)]_off")
	look.effect(PROC_REF(look_effect_noise), operable())

/// The relay hums while it works: its sound loop follows the look, outside the draw.
/obj/machinery/ntnet_relay/proc/look_effect_noise(working) as null
	if(working)
		if(!noisy)
			soundloop.start()
			noisy = TRUE
	else
		soundloop.stop()
		noisy = FALSE

/obj/machinery/ntnet_relay/proc/work_step(datum/act/timer/A) as null
	if(operable())
		set_use_power(USE_POWER_ACTIVE)
	else
		set_use_power(USE_POWER_IDLE)

	if(dos_overload)
		set_dos_overload(max(0, dos_overload - dos_dissipate))

	// If DoS traffic exceeded capacity, crash.
	if((dos_overload > dos_capacity) && !dos_failure)
		set_dos_failure(1)
		GLOB.ntnet_global.add_log("Quantum relay switched from normal operation mode to overload recovery mode.")
	// If the DoS buffer reaches 0 again, restart.
	if((dos_overload == 0) && dos_failure)
		set_dos_failure(0)
		GLOB.ntnet_global.add_log("Quantum relay switched from overload recovery mode to normal operation mode.")

/obj/machinery/ntnet_relay/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = num) */ = list()
	data["enabled"] = enabled
	data["dos_capacity"] = dos_capacity
	data["dos_overload"] = dos_overload
	data["dos_crashed"] = dos_failure
	return data

/obj/machinery/ntnet_relay/proc/ui_act_restart(datum/act/op/A) as num
	set_dos_overload(0)
	set_dos_failure(0)
	GLOB.ntnet_global.add_log("Quantum relay manually restarted from overload recovery mode to normal operation mode.")
	. = TRUE

/obj/machinery/ntnet_relay/proc/ui_act_toggle(datum/act/op/A) as num
	set_enabled(!enabled)
	GLOB.ntnet_global.add_log("Quantum relay manually [enabled ? "enabled" : "disabled"].")
	. = TRUE

/obj/machinery/ntnet_relay/proc/ui_act_purge(datum/act/op/A) as num
	LAZYCLEARLIST(GLOB.ntnet_global.banned_nids)
	GLOB.ntnet_global.add_log("Manual override: Network blacklist cleared.")
	. = TRUE

/obj/machinery/ntnet_relay/proc/register_initial_relay() as null
	assign_uid()
	default_apply_parts()
	if(GLOB.ntnet_global)
		rel_add(GLOB.ntnet_global, nameof(/datum/ntnet::relays), src)
		NTNet_static = GLOB.ntnet_global // a registered singleton: shared
		GLOB.ntnet_global.add_log("New quantum relay activated. Current amount of linked relays: [length(NTNet().relays)]")
	soundloop.start() // Have to do this here bc it starts on

// NTNet (a registered singleton) lists us in its relays relation list; attacking DoS programs
// list themselves in our dos_sources relation list. Both leave on their own when either end dies.

// NTNet logs the lost relay and DoS programs report it.
/obj/machinery/ntnet_relay/on_destroy(force as num)
	if(NTNet())
		NTNet().add_log("Quantum relay connection severed. Current amount of linked relays: [length(NTNet().relays) - (src in NTNet().relays ? 1 : 0)]")
	for(var/datum/computer_file/program/ntnet_dos/D in dos_sources)
		D.set_error("Connection to quantum relay severed")
	..()

/obj/machinery/ntnet_relay

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/ntnet_relay/step_start_condition()
	return TRUE // sets its power draw

/// A shared (registered) definition/flyweight: never cleared.
/obj/machinery/ntnet_relay/proc/NTNet() as /datum/ntnet
	return NTNet_static
