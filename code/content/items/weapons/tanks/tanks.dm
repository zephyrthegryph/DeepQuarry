#define TANK_IDEAL_PRESSURE 1015 //Arbitrary.

/obj/item/tank
	material_template = /datum/material_template/pressure
	material_total = SHEET_MATERIAL_AMOUNT
	name = "tank"
	icon = 'icons/obj/tank.dmi'
	sprite_sheets = list(
		SPECIES_TESHARI = 'icons/inventory/back/mob_teshari.dmi'
		)

	var/gauge_icon = "indicator_tank" as text|null
	var/last_gauge_pressure as num|null
	var/gauge_cap = 6 as num

	w_class = ITEMSIZE_NORMAL


	var/datum/gas_mixture/air_contents = null
	var/distribute_pressure = ONE_ATMOSPHERE as num
	// The tank's integrity is its pressure seal: over-pressure and heat wear it
	// down (tank_stress) and it recovers while the tank is at rest. At zero the
	// seal has failed; the tank ruptures if it is still over-pressured.
	max_integrity = 200
	var/valve_welded = 0 as num
	var/obj/item/tankassemblyproxy/proxyassembly

	var/volume = 70 as num
	var/manipulated_by = null		/* Used by _onclick/hud/screen_objects.dm internals to determine if someone has messed with our tank or not. */ //: text|null
						//If they have and we haven't scanned it with the PDA or gas analyzer then we might just breath whatever they put in it.

	var/failure_temp = 173 as num //173 deg C Borate seal (yes it should be 153 F, but that's annoying)
	var/wired = 0 as num



CAPABILITIES(/obj/item/tank)
	configure(atom_rules(description_antag = "Each tank may be incited to burn by attaching wires and an igniter assembly, though the igniter can only be used once and the mixture only burn if the igniter pushes a flammable gas mixture above the minimum burn temperature (126ºC). \
	Wired and assembled tanks may be disarmed with a set of wirecutters. Any exploding or rupturing tank will generate shrapnel, assuming their relief valves have been welded beforehand. Even if not, they can be incited to expel hot gas on ignition if pushed above 173ºC. \
	Relatively easy to make, the single tank bomb requries no tank transfer valve, and is still a fairly formidable weapon that can be manufactured from any tank."))
	configure(movable_motion(throw_range = 4, throw_speed = 1))
	setup(PROC_REF(start_up))
	configure(item_worn(slots = SLOT_BACK))
	configure(item_thrown(force = 10.0))
	configure(item_combat(force = 5.0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_GASCAN, pickup = SFX_ITEMS_PICKUP_GASCAN))
	// The tank reacts its gas and checks its seal every 2 s while it is leaking, damaged, or held or worn by a mob. MANY tanks
	// during rounds are never touched, and an intact, sealed tank lying about has no reason to explode spontaneously.
	every(2 SECONDS, then(PROC_REF(tank_step)), when = any_of(nameof(leaking), nameof(seal_damaged), nameof(handled)))
	owns_one(nameof(air_contents), /datum/gas_mixture)
	owns_one(nameof(proxyassembly), /obj/item/tankassemblyproxy)
	interface("Tank", state = nameof(GLOB.tgui_deep_inventory_state))
	ui_shape(tankPressure = int(), releasePressure = int(), defaultReleasePressure = int(), minReleasePressure = int(), maxReleasePressure = int(), connected = nullable(bool()), maskConnected = nullable(bool())) // connected and maskConnected are absent when the viewer is not a carbon in or holding the tank
	without("ui_open")
	op("pressure", ui_act("pressure", arg("pressure")), then(PROC_REF(ui_act_pressure)))
	op("toggle", ui_act("toggle"), then(PROC_REF(ui_act_toggle)))
	op("use_wirecutter", tool(TOOL_WIRECUTTER), starts(PROC_REF(wirecutter_started)), wait(PROC_REF(wirecutter_time)), on_interrupt(PROC_REF(wire_clip_slipped)), then(PROC_REF(wirecutter_used)))
	op("use_welder", tool(TOOL_WELDER), needs(req_welder_lit()), costs(RES_FUEL, 1), starts(PROC_REF(welder_started)), wait(PROC_REF(welder_time)), on_interrupt(PROC_REF(welder_act_timed_failed)), then(PROC_REF(welder_used)))
	op("attach_assembly", item(/obj/item/assembly_holder), priority(OP_PRIORITY_PART), label("Attach assembly"), needs(req(PROC_REF(is_wired), because = MSG(tank/needs_wires))), begins(MSG(tank/attaching)), wait(5 SECONDS), on_interrupt(PROC_REF(attach_stopped)), then(PROC_REF(assembly_attached)))
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("tank_item", item(/obj/item), label("Tank item"), then(PROC_REF(tank_item)))

/// The tank's assembly proxy, made on first need: only a tank an assembly is taped to (a tank bomb) has one, so an ordinary tank makes no second object. Reads that
/// only ask whether an assembly is attached use `proxyassembly?.assembly`.
/obj/item/tank/proc/proxy() as /obj/item/tankassemblyproxy
	if(!proxyassembly)
		var/obj/item/tankassemblyproxy/made = new /obj/item/tankassemblyproxy(src)
		rel_set(made, nameof(made.tank), src)
		rel_set(src, nameof(proxyassembly), made)
	return proxyassembly

/obj/item/tank/proc/start_up() as null
	BOOT_PHASE_BEGIN(bp_blueprint)
	apply_blueprint_effects()
	BOOT_PHASE_END(bp_blueprint, "tank start_up: blueprint effects", src)
	BOOT_PHASE_BEGIN(bp_gauge)
	update_gauge()
	BOOT_PHASE_END(bp_gauge, "tank start_up: gauge", src)

DECLARE_GAS(/obj/item/tank, "air_contents", "volume", T20C, null)

/// TRUE while the relief valve or a failed seal is venting.
/obj/item/tank/var/leaking = FALSE as num
/// TRUE while the seal is below max integrity. Kept by on_update_integrity(), the hook every
/// integrity write (take_damage, repair_damage, update_integrity) goes through.
/obj/item/tank/var/seal_damaged = FALSE as num
/// TRUE while a mob holds or wears the tank (set by equipped(), cleared by dropped()).
/obj/item/tank/var/handled = FALSE as num

/obj/item/tank/on_update_integrity(old_value as num, new_value as num)
	. = ..()
	set_seal_damaged(new_value < max_integrity)

// a tank in a transfer valve leaves the valve.
/obj/item/tank/on_destroy(force as num)
	if(istype(loc, /obj/item/transfer_valve))
		var/obj/item/transfer_valve/TTV = loc
		TTV.remove_tank(src)
	..()

/obj/item/tank/material_environment_begin_leak()
	set_leaking(TRUE)
	return ..()

/obj/item/tank/material_environment_repaired()
	set_leaking(FALSE)
	repair_damage(max_integrity)
	return ..()

/obj/item/tank/material_environment_owns_leak()
	return TRUE

/obj/item/tank/material_environment_rupture()
	// The established tank rupture path supplies fragments, gas release, and
	// explosion strength. Drive it by state instead of bypassing it with qdel.
	update_integrity(0)
	set_leaking(TRUE)
	check_status()

/obj/item/tank/equipped() // Note that even grabbing into a hand calls this, so it should be fine as a 'has a player touched this'
	. = ..()
	// An attempt at optimization. There are MANY tanks during rounds that will never get touched.
	// Don't see why any of those would explode spontaneously. So only tanks that players touch get processed.
	// Held or worn, it is watched (handled gates the every()).
	set_handled(TRUE)

/obj/item/tank/dropped(mob/user, equipping as num, slot as text)
	. = ..()
	if(!ismob(loc))
		set_handled(FALSE)

/obj/item/tank/examine(mob/user)
	. = ..()
	if(loc == user)
		var/celsius_temperature = air_contents.return_temperature() - T0C
		var/descriptive
		switch(celsius_temperature)
			if(300 to INFINITY)
				descriptive = "furiously hot"
			if(100 to 300)
				descriptive = "hot"
			if(80 to 100)
				descriptive = "warm"
			if(40 to 80)
				descriptive = "lukewarm"
			if(20 to 40)
				descriptive = "room temperature"
			if(-20 to 20)
				descriptive = "cold"
			else
				descriptive = "bitterly cold"
		. += span_notice("\The [src] feels [descriptive].")

	if(proxyassembly?.assembly || wired)
		. += span_warning("It seems to have [wired? "some wires ": ""][wired && proxyassembly?.assembly? "and ":""][proxyassembly?.assembly ? "some sort of assembly ":""]attached to it.")
	if(src.valve_welded)
		. += span_warning("\The [src] emergency relief valve has been welded shut!")

/// Old attackby (its ..() ran first; the base item handling now follows the pass).
/obj/item/tank/proc/tank_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if (istype(src.loc, /obj/item/assembly))
		set_icon(src.loc)

	else if (istype(W,/obj/item/latexballon))
		var/obj/item/latexballon/LB = W
		LB.blow(src)
		src.add_fingerprint(user)

	if(istype(W, /obj/item/stack/cable_coil))
		var/obj/item/stack/cable_coil/C = W
		if(C.use(1))
			set_wired(1)
			to_chat(user, span_notice("You attach the wires to the tank."))

	return OP_PASS

MSG_DEF_SELF(tank/needs_wires, span_notice("You need to wire the device up first."))
MSG_DEF_SELF(tank/attaching, span_notice("You begin attaching the assembly to %T%."))

/obj/item/tank/proc/is_wired(datum/act/op/A) /*returns: path*/
	return wired ? null : /datum/msg/tank/needs_wires

/obj/item/tank/proc/assembly_attached(datum/act/op/A) as null
	var/obj/item/W = A.held
	var/mob/user = A.actor
	to_chat(user, span_notice("You finish attaching the assembly to \the [src]."))
	var/log_line = "[key_name(user)] attached an assembly to a wired [src]. Temp: [src.air_contents.return_temperature()-T0C]"
	LAZYADD(GLOB.bombers, log_line)
	message_admins("[key_name_admin(user)] attached an assembly to a wired [src]. Temp: [src.air_contents.return_temperature()-T0C]")
	assemble_bomb(W,user)

/obj/item/tank/proc/attach_stopped(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You stop attaching the assembly."))

/// The wires clipped with a device on them take ten careful seconds, bare wires one.
/obj/item/tank/proc/wirecutter_time(datum/act/op/A) as num
	if(wired && proxyassembly?.assembly)
		return 10 SECONDS
	return wired ? 1 SECOND : 0

/obj/item/tank/proc/wirecutter_started(datum/act/op/A) as null
	if(wired && proxyassembly?.assembly)
		to_chat(A.actor, span_notice("You carefully begin clipping the wires that attach to the tank."))

/obj/item/tank/proc/wirecutter_used(datum/act/op/A) as num
	if(!wired)
		to_chat(A.actor, span_notice("There are no wires to cut!"))
		return OP_OK
	if(proxyassembly?.assembly)
		wirecutter_act_timed_done(A.actor)
	else
		wirecutter_act_timed_done2(A.actor)
	return OP_OK

/// Interrupted while clipping a live assembly: a slip bumps the igniter.
/obj/item/tank/proc/wire_clip_slipped(datum/act/op/A) as null
	if(!(wired && proxyassembly?.assembly))
		return
	to_chat(A.actor, span_danger("You slip and bump the igniter!"), type = MESSAGE_TYPE_WARNING)
	if(prob(85))
		proxyassembly?.receive_signal()

/obj/item/tank/proc/wirecutter_act_timed_done(mob/user) as null
	set_wired(0)
	to_chat(user, span_notice("You cut the wire and remove the device."))

	var/obj/item/assembly_holder/assy = proxyassembly?.assembly
	if(assy.a_left && assy.a_right)
		assy.dropInto(user.loc)
		set_item_master(assy, null)
		rel_clear(proxyassembly, nameof(/obj/item/integrated_circuit::assembly))
	else
		if(!proxyassembly?.assembly.a_left)
			assy.a_right.dropInto(user.loc)
			rel_clear(assy.a_right, nameof(/obj/item/assembly::holder))
			rel_take(assy, nameof(assy.a_right))
			rel_clear(proxyassembly, nameof(/obj/item/integrated_circuit::assembly))
			destroyed(assy, user)
	set_last_gauge_pressure(0)
	update_gauge()
/obj/item/tank/proc/wirecutter_act_timed_done2(mob/user) as null
	to_chat(user, span_notice("You quickly clip the wire from the tank."))
	set_wired(0)

/// Four seconds of welding on a valve that is still open.
/obj/item/tank/proc/welder_time(datum/act/op/A) as num
	return valve_welded ? 0 : 4 SECONDS

/obj/item/tank/proc/welder_started(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!valve_welded)
		to_chat(user, span_notice("You begin welding the \the [src] emergency pressure relief valve."))
		var/obj/item/weldingtool/WT = A.held.get_welder()
		WT?.eyecheck(user)

/obj/item/tank/proc/welder_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(valve_welded)
		to_chat(user, span_notice("The emergency pressure relief valve has already been welded."))
	else
		to_chat(user, span_notice("You carefully weld \the [src] emergency pressure relief valve shut.") + " " + span_warning("\The [src] may now rupture under pressure!"))
		set_valve_welded(1)
		set_leaking(FALSE)
	add_fingerprint(user)
	return OP_OK

/obj/item/tank/proc/welder_act_timed_failed(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	var/obj/item/weldingtool/WT = tool.get_welder()
	var/log_line = "[key_name(user)] attempted to weld a [src]. [src.air_contents.return_temperature()-T0C]"
	LAZYADD(GLOB.bombers, log_line)
	message_admins("[key_name_admin(user)] attempted to weld a [src]. [src.air_contents.return_temperature()-T0C]")
	if(WT?.welding)
		to_chat(user, span_danger("You accidentally rake \the [tool] across \the [src]!"), type = MESSAGE_TYPE_WARNING)
		set_max_integrity(max_integrity - (rand(20,60)))
		if(get_integrity() > max_integrity)
			update_integrity(max_integrity)
		heat_add(src.air_contents, rand(2000,50000), HEAT_SOURCE_OTHER)

/// Old attack_self.
/obj/item/tank/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	if (!(src.air_contents))
		return TRUE
	tgui_interact(user)

	// There's GOT to be a better way to do this
	if (proxyassembly?.assembly)
		proxyassembly?.assembly.attack_self(user)
	return TRUE

/// /obj/item/tank's window data.
/obj/item/tank/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data /*: list(text = num) */ = list()
	data["tankPressure"] = round(air_contents.return_pressure() ? air_contents.return_pressure() : 0)
	data["releasePressure"] = round(distribute_pressure ? distribute_pressure : 0)
	data["defaultReleasePressure"] = round(TANK_DEFAULT_RELEASE_PRESSURE)
	data["minReleasePressure"] = 0
	data["maxReleasePressure"] = round(TANK_MAX_RELEASE_PRESSURE)

	var/mob/living/carbon/C = user
	if(!istype(C))
		C = loc.loc
	if(!istype(C))
		return data

	if(C.internal == src)
		data["connected"] = TRUE
	else
		data["connected"] = FALSE

	data["maskConnected"] = FALSE
	if(C.get_equipped_item(SLOT_ID_MASK) && (worn_of(C.get_equipped_item(SLOT_ID_MASK)).flags & AIRTIGHT))
		data["maskConnected"] = TRUE
	else if(ishuman(C))
		var/mob/living/carbon/human/H = C
		if(H.get_equipped_item(SLOT_ID_HEAD) && (worn_of(H.get_equipped_item(SLOT_ID_HEAD)).flags & AIRTIGHT))
			data["maskConnected"] = TRUE

	return data

/obj/item/tank/proc/ui_act_pressure(datum/act/op/A, pressure_arg) as num
	var/mob/user = A.actor
	var/pressure = pressure_arg
	if(pressure == "reset")
		pressure = TANK_DEFAULT_RELEASE_PRESSURE
		. = TRUE
	else if(pressure == "min")
		pressure = 0
		. = TRUE
	else if(pressure == "max")
		pressure = TANK_MAX_RELEASE_PRESSURE
		. = TRUE
	else if(isnum(pressure))
		. = TRUE
	if(.)
		set_distribute_pressure(clamp(round(pressure), 0, TANK_MAX_RELEASE_PRESSURE))
	add_fingerprint(user)

/obj/item/tank/proc/ui_act_toggle(datum/act/op/A) as num
	var/mob/user = A.actor
	toggle_valve(user)
	. = TRUE
	add_fingerprint(user)

/obj/item/tank/proc/toggle_valve(mob/user) as null
	if(istype(loc,/mob/living/carbon))
		var/mob/living/carbon/location = loc
		if(location.internal == src)
			rel_clear(location, nameof(location.internal))
			hud_of(location)?.internals?.icon_state = "internal0"
			to_chat(user, span_notice("You close the tank release valve."))
			if (hud_of(location)?.internals)
				hud_of(location)?.internals?.icon_state = "internal0"
		else
			var/can_open_valve
			if(location.get_equipped_item(SLOT_ID_MASK) && (worn_of(location.get_equipped_item(SLOT_ID_MASK)).flags & AIRTIGHT))
				can_open_valve = 1
			else if(ishuman(location))
				var/mob/living/carbon/human/H = location
				if(H.get_equipped_item(SLOT_ID_HEAD) && (worn_of(H.get_equipped_item(SLOT_ID_HEAD)).flags & AIRTIGHT))
					can_open_valve = 1

			if(can_open_valve)
				rel_set(location, nameof(location.internal), src)
				to_chat(user, span_notice("You open \the [src] valve."))
				if (hud_of(location)?.internals)
					hud_of(location)?.internals?.icon_state = "internal1"
			else
				to_chat(user, span_warning("You need something to connect to \the [src]."))

/obj/item/tank/remove_air(amount as num)
	return air_contents.remove(amount)

/obj/item/tank/proc/remove_air_by_flag(flag as num, amount as num) as /datum/gas_mixture
	return air_contents.remove_by_flag(flag, amount)

/obj/item/tank/return_air()
	return air_contents

/obj/item/tank/assume_air(datum/gas_mixture/giver)
	air_contents.merge(giver)

	check_status()
	return 1

/obj/item/tank/proc/remove_air_volume(volume_to_return as num) as /datum/gas_mixture
	if(!air_contents)
		return null

	var/tank_pressure = air_contents.return_pressure()
	if(tank_pressure < distribute_pressure)
		set_distribute_pressure(tank_pressure)

	var/moles_needed = distribute_pressure*volume_to_return/(R_IDEAL_GAS_EQUATION*air_contents.return_temperature())

	return remove_air(moles_needed)

/obj/item/tank/proc/tank_step(datum/act/timer/A) as null
	if(!air_contents)
		return
	//Allow for reactions
	air_contents.react() //cooking up air tanks - add phoron and oxygen, then heat above PLASMA_MINIMUM_BURN_TEMPERATURE
	if(gauge_icon)
		update_gauge()
	check_status()

/// A wired tank shows its wiring, the assembly taped to it, and the pressure gauge.
/obj/item/tank/draw(datum/look/look)
	..()
	if(wired)
		look.overlay("bomb_assembly")
		look.watch(proxy())
		var/obj/item/assembly_holder/assembly = proxyassembly?.assembly
		if(assembly)
			look.watch_look(assembly)
			var/icon/test = getFlatIcon(assembly)
			test.Shift(SOUTH,1)
			test.Shift(WEST,3)
			look.overlay(test)
	if(gauge_icon && !isnull(last_gauge_pressure))
		look.overlay("[gauge_icon][(last_gauge_pressure == -1) ? "overload" : last_gauge_pressure]")

/obj/item/tank/proc/update_gauge() as null
	var/gauge_pressure = 0
	if(air_contents)
		gauge_pressure = air_contents.return_pressure()
		if(gauge_pressure > TANK_IDEAL_PRESSURE)
			gauge_pressure = -1
		else
			gauge_pressure = round((gauge_pressure/TANK_IDEAL_PRESSURE)*gauge_cap)

	if(gauge_pressure == last_gauge_pressure)
		return

	set_last_gauge_pressure(gauge_pressure)

/obj/item/tank/proc/check_status() as num
	//Handle exploding, leaking, and rupturing of the tank

	if(!air_contents)
		return 0

	var/pressure = air_contents.return_pressure()
	var/datum/gas_mixture/environment = loc?.return_air()
	if(QDELETED(src))
		return 0
	var/material_rupture_pressure = material_environment_pressure_limit(TANK_RUPTURE_PRESSURE, MATERIAL_TANK_REFERENCE_RADIUS, MATERIAL_TANK_REFERENCE_THICKNESS, air_contents.return_temperature())
	var/pressure_scale = material_rupture_pressure / TANK_RUPTURE_PRESSURE
	var/material_leak_pressure = TANK_LEAK_PRESSURE * pressure_scale
	var/material_fragment_pressure = TANK_FRAGMENT_PRESSURE * pressure_scale
	var/material_fragment_scale = TANK_FRAGMENT_SCALE * pressure_scale
	var/datum/material/insulation = material_for_role(MATERIAL_ROLE_INSULATION)
	var/datum/material/plastic = get_material_by_name(MAT_PLASTIC)
	var/material_failure_temperature = T0C + failure_temp
	if(insulation && plastic?.melting_point())
		material_failure_temperature = T0C + failure_temp * insulation.melting_point() / plastic.melting_point()

	if(pressure > material_fragment_pressure)
		if(get_integrity() <= 70)
			if(!istype(src.loc,/obj/item/transfer_valve))
				message_admins("Explosive tank rupture! last key to touch the tank was [forensic_data?.get_lastprint()].")
				log_game("Explosive tank rupture! last key to touch the tank was [forensic_data?.get_lastprint()].")

			//Give the gas a chance to build up more pressure through reacting
			air_contents.react()
			air_contents.react()
			air_contents.react()

			pressure = air_contents.return_pressure()
			var/strength = ((pressure-material_fragment_pressure)/material_fragment_scale)

			var/mult = ((src.air_contents.return_volume()/140)**(1/2)) * (air_contents.total_moles()**(2/3))/((29*0.64) **(2/3)) //tanks appear to be experiencing a reduction on scale of about 0.64 total moles
			//tanks appear to be experiencing a reduction on scale of about 0.64 total moles

			var/turf/simulated/T = get_turf(src)
			T.hotspot_expose(src.air_contents.return_temperature(), 70, 1)
			if(!T)
				return

			T.assume_air(air_contents)
			explosion(
				get_turf(loc),
				round(min(BOMBCAP_DVSTN_RADIUS, ((mult)*strength)*0.15)),
				round(min(BOMBCAP_HEAVY_RADIUS, ((mult)*strength)*0.35)),
				round(min(BOMBCAP_LIGHT_RADIUS, ((mult)*strength)*0.80)),
				round(min(BOMBCAP_FLASH_RADIUS, ((mult)*strength)*1.20)),
				)

			var/num_fragments = round(rand(8,10) * sqrt(strength * mult))
			src.fragmentate(T, num_fragments, rand(5) + 7, list(/obj/item/projectile/bullet/pellet/fragment/tank/small = 7,/obj/item/projectile/bullet/pellet/fragment/tank = 2,/obj/item/projectile/bullet/pellet/fragment/strong = 1))

			if(istype(loc, /obj/item/transfer_valve))
				var/obj/item/transfer_valve/TTV = loc
				TTV.remove_tank(src)
				spent(TTV)

			if(src)
				destroyed(src)

		else
			tank_stress(70)

	else if(pressure > material_rupture_pressure)
		#ifdef FIREDBG
		log_world(span_warning("[x],[y] tank is rupturing: [pressure] kPa, integrity [get_integrity()]"))
		#endif

		air_contents.react()

		if(get_integrity() <= 0)
			var/turf/simulated/T = get_turf(src)
			if(!T)
				return
			T.assume_air(air_contents)
			play_sfx(src, SFX_WEAPONS_GUNSHOT_SHOTGUN)
			visible_message("[icon2html(src,exterior_viewers(src))] " + span_danger("\The [src] flies apart!"), span_warning("You hear a bang!"), chat_type = MESSAGE_TYPE_WARNING)
			T.hotspot_expose(air_contents.return_temperature(), 70, 1)

			var/strength = 1+((pressure-material_leak_pressure)/material_fragment_scale)

			var/mult = (air_contents.total_moles()**2/3)/((29*0.64) **2/3) //tanks appear to be experiencing a reduction on scale of about 0.64 total moles

			var/num_fragments = round(rand(6,8) * sqrt(strength * mult)) //Less chunks, but bigger
			src.fragmentate(T, num_fragments, 7, list(/obj/item/projectile/bullet/pellet/fragment/tank/small = 1,/obj/item/projectile/bullet/pellet/fragment/tank = 5,/obj/item/projectile/bullet/pellet/fragment/strong = 4))

			if(istype(loc, /obj/item/transfer_valve))
				var/obj/item/transfer_valve/TTV = loc
				TTV.remove_tank(src)

			spent(src)

		else
			if(!valve_welded)
				tank_stress(30)
				set_leaking(TRUE)
			else
				tank_stress(50)

	else if(leaking || pressure > material_leak_pressure || air_contents.return_temperature() > material_failure_temperature)

		if((get_integrity() <= 170 || src.leaking) && !valve_welded)
			var/turf/simulated/T = get_turf(src)
			if(!T)
				return
			environment = loc.return_air()
			var/env_pressure = environment.return_pressure()
			var/tank_pressure = src.air_contents.return_pressure()

			var/release_ratio = 0.002
			if(tank_pressure)
				release_ratio = CLAMP(sqrt(max(tank_pressure-env_pressure,0)/tank_pressure), 0.002, 1)

			var/datum/gas_mixture/leaked_gas = air_contents.remove_ratio(release_ratio)
			//dynamic air release based on ambient pressure

			T.assume_air(leaked_gas)
			if(!leaking)
				visible_message("[icon2html(src,exterior_viewers(src))] " + span_warning("\The [src] relief valve flips open with a hiss!"), "You hear hissing.")
				play_sfx(src, SFX_EFFECTS_SPRAY)
				set_leaking(TRUE)
				#ifdef FIREDBG
				log_world(span_warning("[x],[y] tank is leaking: [pressure] kPa, integrity [get_integrity()]"))
				#endif

		else
			tank_stress(10)

	else
		if(get_integrity() < max_integrity)
			repair_damage(leaking ? 20 : 10)
			if(get_integrity() >= max_integrity)
				set_leaking(FALSE)

/// Pressure and heat wear on the seal. Armour doesn't help a seal from the inside.
/obj/item/tank/proc/tank_stress(amount as num) as null
	take_damage(amount, BRUTE, null, FALSE)

/// A failed seal is a state, not a wreck: the tank keeps its gas until the next
/// pressure check ruptures or vents it. Fire and acid still destroy it.
/obj/item/tank/atom_destruction(damage_flag as num|text)
	if(damage_flag == FIRE || damage_flag == ACID)
		return ..()
	// A failed seal: pressure_watched() holds through seal_damaged (set by the integrity write).

/////////////////////////////////
///Prewelded tanks
/////////////////////////////////

/obj/item/tank/phoron/welded
	valve_welded = 1
/obj/item/tank/oxygen/welded
	valve_welded = 1

/////////////////////////////////
///Onetankbombs (added as actual items)
/////////////////////////////////

/obj/item/tank/proc/onetankbomb(fill = 1 as num) as null
	var/phoron_amt = 4 + rand(4)
	var/oxygen_amt = 6 + rand(8)

	if(fill == 2)
		phoron_amt = 10
		oxygen_amt = 15
	else if (!fill)
		phoron_amt = 3
		oxygen_amt = 4.5

	src.air_contents.adjust_gas(GAS_PHORON, (phoron_amt) - LINDA_GAS_AMT(src.air_contents, GAS_PHORON))
	src.air_contents.adjust_gas(GAS_O2, (oxygen_amt) - LINDA_GAS_AMT(src.air_contents, GAS_O2))
	// update_values() removed; no-op under LINDA.
	set_valve_welded(1)
	heat_set(src.air_contents, PLASMA_MINIMUM_BURN_TEMPERATURE-1, HEAT_SOURCE_OTHER)

	set_wired(1)

	var/obj/item/assembly_holder/H = new(src)
	rel_set(proxy(), nameof(/obj/item/integrated_circuit::assembly), H)
	set_item_master(H, proxyassembly)

CAPABILITIES(/obj/item/tank/phoron/onetankbomb)
	setup(PROC_REF(assemble_initial_bomb))
	param(nameof(bomb_fill), pos = 1)

/// How full the bomb's tank is filled (its constructor param; a full or small bomb's own default).
/obj/item/tank/phoron/onetankbomb/var/bomb_fill = 1 as num

/// Declared setup: assemble initial bomb, after its parents initialize.
/obj/item/tank/phoron/onetankbomb/proc/assemble_initial_bomb() as null
	onetankbomb(bomb_fill)

CAPABILITIES(/obj/item/tank/oxygen/onetankbomb)
	setup(PROC_REF(assemble_initial_bomb))
	param(nameof(bomb_fill), pos = 1)

/// How full the bomb's tank is filled (its constructor param; a full or small bomb's own default).
/obj/item/tank/oxygen/onetankbomb/var/bomb_fill = 1 as num

/// Declared setup: assemble initial bomb, after its parents initialize.
/obj/item/tank/oxygen/onetankbomb/proc/assemble_initial_bomb() as null
	onetankbomb(bomb_fill)

/obj/item/tank/phoron/onetankbomb/full
	bomb_fill = 2

/obj/item/tank/phoron/onetankbomb/small
	bomb_fill = 0

/obj/item/tank/oxygen/onetankbomb/full
	bomb_fill = 2

/obj/item/tank/oxygen/onetankbomb/small
	bomb_fill = 0

/////////////////////////////////
///Pulled from rewritten bomb.dm
/////////////////////////////////

/obj/item/tankassemblyproxy
	name = "Tank assembly proxy"
	desc = "Used as a stand in to trigger single tank assemblies... but you shouldn't see this."
	var/obj/item/tank/tank = null
	var/obj/item/assembly_holder/assembly = null

CAPABILITIES(/obj/item/tankassemblyproxy)
	configure(item_worn(flags = ABSTRACT))
	ref_one(nameof(tank), /obj/item/tank)
	ref_one(nameof(assembly), /obj/item/assembly_holder)

/obj/item/tankassemblyproxy/receive_signal()	//This is mainly called by the sensor through sense() to the holder, and from the holder to here.
	tank.ignite()	//boom (or not boom if you made shijwtty mix)

/obj/item/tank/proc/assemble_bomb(W /*: /obj/item */,user /*: /mob */) as null	//Bomb assembly proc. This turns assembly+tank into a bomb
	var/obj/item/assembly_holder/S = W
	var/mob/M = user
	if(!S.secured)										//Check if the assembly is secured
		return
	if(isigniter(S.a_left) == isigniter(S.a_right))		//Check if either part of the assembly has an igniter, but if both parts are igniters, then fuck it
		return

	M.drop_item()			//Remove the assembly from your hands
	M.remove_from_mob(src)	//Remove the tank from your character,in case you were holding it
	M.put_in_hands(src)		//Equips the bomb if possible, or puts it on the floor.

	rel_set(proxy(), nameof(/obj/item/integrated_circuit::assembly), S) //Tell the bomb about its assembly part
	set_item_master(S, proxyassembly) //Tell the assembly about its new owner
	S.forceMove(src)			//Move the assembly

	return

/obj/item/tank/proc/ignite() as null	//This happens when a bomb is told to explode

	var/obj/item/assembly_holder/assy = proxyassembly?.assembly
	var/ign = assy.a_right
	var/obj/item/other = assy.a_left

	if (isigniter(assy.a_left))
		ign = assy.a_left
		other = assy.a_right

	other.dropInto(get_turf(src))
	destroyed(ign)
	set_item_master(assy, null)
	rel_clear(proxyassembly, nameof(/obj/item/integrated_circuit::assembly))
	destroyed(assy)
	src.update_gauge()

	heat_add(air_contents, 15000, HEAT_SOURCE_OTHER)

/obj/item/tankassemblyproxy/HasProximity(turf/T, WF /*: /atom/movable */, old_loc /*: /atom */)
	if(isnull(WF))
		return
	var/atom/movable/AM = WF
	if(isnull(AM))
		log_runtime("DEBUG: HasProximity called without reference on [src].")
		return
	assembly?.HasProximity(T, WF, old_loc)

/obj/item/tankassemblyproxy/Moved(old_loc /*: /atom */, direction as num, forced as num)
	if(isturf(old_loc))
		unsense_proximity(callback = TYPE_PROC_REF(/atom,HasProximity), center = old_loc)
	if(isturf(loc))
		sense_proximity(callback = TYPE_PROC_REF(/atom,HasProximity))

#undef TANK_IDEAL_PRESSURE

// The tank owns its proxy (implicit OWN); the proxy names the tank back (one-sided REL). The
// assembly holder sits in the tank's contents, so the proxy only names it (REL view).
