#define AMPLIFIER_STRENGTH 0.2 //Each tier of capacitor increases the amplifier's strength by this much. At 5 rating, 100% increase per relay.

/obj/machinery/power/tesla_coil
	name = "tesla coil"
	desc = "Balanced power generation and zapping."
	icon = 'icons/obj/tesla_engine/tesla_coil.dmi'
	icon_state = "coil0"
	var/icontype = "coil" as text
	anchored = FALSE
	density = TRUE

	// Executing a traitor caught releasing tesla was never this fun!
	can_buckle = TRUE


	var/power_loss = 2 as num
	var/input_power_multiplier = 1 as num
	var/zap_cooldown = 10 as num
	COOLDOWN_DECLARE(zap_cooldown_until)
	var/zap_range = 5 as num
	var/lossy_transfer = TRUE as num  //If true, we lose power upon shooting the next beam by our power_loss var. Only comes to play if power_loss is > 1

/obj/machinery/power/tesla_coil/examine(mob/user)
	. = ..()
	if(anchored)
		. += span_notice("It has been securely bolted down and is ready for operation.")
	else
		. += span_warning("It is not secured!")

	if(Adjacent(user))

		var/power_calculated = FALSE
		if(input_power_multiplier != 1) //Greater than 1 or less than 1.
			if(power_loss != 1)
				. += span_info("This tesla coil will increase any power it produces by [((input_power_multiplier/power_loss) - 1) * 100]%.")
				power_calculated = TRUE
			else
				. += span_info("This tesla coil will increase any power it produces by [(input_power_multiplier - 1) * 100]%.")
		if(!power_calculated || lossy_transfer)
			if(power_loss != 1) //If set to 1, we don't lose power upon shooting the next.
				. += span_warning("This tesla coil will relay power with a [(1/power_loss) * 100]% loss.")

		if(zap_range)
			. += span_info("This tesla coil produces bolts that will reach out [zap_range] tiles.")
		else
			. += span_warning("This tesla coil does not produce bolts!")

// The tesla coils (doc/rewrite/final_api.html section 16): an energy ball's bolt that strikes a coil is turned into power on its cable network
// (coil_act(): power / power_loss * input_power_multiplier, supplied for the next power step) and arced on; the subtypes relay, split, amplify,
// recast or only collect it. A multitool behind the open panel turns a coil into another kind, keeping its parts; a grab buckles someone to it.
// The curves are pinned in code/tests/unit_tests/power_plants_behaviour.dm (tesla_coil_curves).
CAPABILITIES(/obj/machinery/power/tesla_coil)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/tesla_coil, maintenance_flags = MACHINE_MAINT_STANDARD_MOVABLE))
	configure(buckle_rules(lying = FALSE))
	space(SPACE_PANEL, door = nameof(panel_open))
	wires(name = "Tesla coil", count = 1, tools = FALSE)
	on_wire(WIRE_TESLACOIL_ZAP, pulse = PROC_REF(zap_wire_pulsed))
	part_replacement()
	op("buckle", hand(), label("Buckle"), when(req_empty_hand()), when_proc(PROC_REF(grabbing)), wait(0), then(PROC_REF(buckle_pulled)))
	op("modify", tool(TOOL_MULTITOOL), label("Modify"), wait(0), at(SPACE_PANEL),
		asks(/datum/prompt/choice, fields = list("title" = "Tesla Selection", "question" = "Which tesla do you wish to change it into?", "choices" = list("Normal", "Relay", "Splitter", "Amplifier", "Recaster", "Collector"))),
		then(PROC_REF(modified)))
	default_parts()


/obj/machinery/power/tesla_coil/proc/zap_wire_pulsed(datum/act/A) as null
	zap()

/obj/machinery/power/tesla_coil/RefreshParts()
	zap_cooldown = 10
	input_power_multiplier = get_part_rating(/obj/item/stock_parts/capacitor)
	zap_cooldown -= (input_power_multiplier - get_part_count(/obj/item/stock_parts/capacitor))

/obj/machinery/power/tesla_coil/draw(datum/look/look)
	..()
	look.state("[icontype][panel_open ? "_open" : ""][anchored]")

/// Pulling someone: the empty hand buckles them.
/proc/tesla_buckle_grabbing(datum/act/op/A) as num
	var/mob/user = A.actor
	READS_FROM(user)
	return !!user?.pulling_target()

/obj/machinery/power/tesla_coil/proc/grabbing(datum/act/op/A) as num
	return tesla_buckle_grabbing(A)

/// A grab-intent hand buckles whoever the actor is pulling to it.
/obj/machinery/power/tesla_coil/proc/buckle_pulled(datum/act/op/A) as num
	user_buckle_mob(A.actor?.pulling_target(), A.actor)
	return OP_OK

/// The multitool's answer: the coil is rebuilt as the chosen kind, with its parts.
/obj/machinery/power/tesla_coil/proc/modified(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/request/R = A.answer
	var/modification_decision = R?.value
	if(!modification_decision || QDELETED(src) || QDELETED(user))
		return OP_OK
	var/turf = get_turf(src)
	if(!turf)
		return OP_OK
	var/obj/machinery/power/tesla_coil/new_coil
	switch(modification_decision)
		if("Normal")
			new_coil = new(turf)
		if("Relay")
			new_coil = new /obj/machinery/power/tesla_coil/relay(turf)
		if("Splitter")
			new_coil = new /obj/machinery/power/tesla_coil/splitter(turf)
		if("Amplifier")
			new_coil = new /obj/machinery/power/tesla_coil/amplifier(turf)
		if("Recaster")
			new_coil = new /obj/machinery/power/tesla_coil/recaster(turf)
		if("Collector")
			new_coil = new /obj/machinery/power/tesla_coil/collector(turf)
		else //Should never happen.
			return OP_OK

	// Carry the installed parts over to new_coil (roadmap C6). new_coil made its own default
	// parts with it (start_circuit()), so delete those before src's parts replace them.
	adopt_parts()
	for(var/obj/item/default_part in new_coil.slot_contents(CONTAINER_SLOT_INTERNALS))
		if(default_part != new_coil.circuit)
			spent(default_part)
	for(var/obj/item/stock_parts/C in component_parts)
		rel_take(src, nameof(component_parts), C)
		move_into(new_coil, CONTAINER_SLOT_INTERNALS, C)
	rel_take_all(new_coil, nameof(new_coil.component_parts))
	for(var/obj/item/I in new_coil.slot_contents(CONTAINER_SLOT_INTERNALS))
		if(I == new_coil.circuit)
			continue
		rel_add(new_coil, nameof(new_coil.component_parts), I)
	new_coil.RefreshParts()

	new_coil.set_anchored(anchored)

	to_chat(user, span_notice("You modify \the [src]. It is now a [lowertext(modification_decision)]! You close the access panel."))
	spent(src, user)
	return OP_OK

/obj/machinery/power/tesla_coil/proc/coil_act(power as num, explosive as num, current_jumps as num) as null
	var/power_produced = power / power_loss
	add_avail(power_produced*input_power_multiplier)
	flick("[icontype]hit", src)
	play_sfx(src, SFX_EFFECTS_LIGHTNINGSHOCK)
	tesla_zap(src, zap_range, power_produced, current_jumps = current_jumps)

//Unused.
/obj/machinery/power/tesla_coil/proc/zap(power as num, explosive, current_jumps as num) as num
	if(!COOLDOWN_FINISHED(src, zap_cooldown_until) || !power_region)
		return FALSE
	COOLDOWN_START(src, zap_cooldown_until, zap_cooldown)
	var/coeff = (20 - ((input_power_multiplier - 1) * 3))
	coeff = max(coeff, 10)
	power = (power_avail(power_region)/2)
	draw_power(power)
	play_sfx(src, SFX_EFFECTS_LIGHTNINGSHOCK)
	tesla_zap(src, zap_range, power/(coeff/2), current_jumps = current_jumps)

CAPABILITIES(/obj/machinery/power/tesla_coil/relay)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/tesla_coil))

/obj/machinery/power/tesla_coil/relay
	name = "tesla relay coil"
	desc = "Designed to move power around rather. Creates no power on its own."
	icon_state = "relay0"
	icontype = "relay"


	power_loss = 1

	var/relay_efficiency = 0.9 as num

/obj/machinery/power/tesla_coil/relay/RefreshParts()
	..()
	input_power_multiplier = 1 //So we don't show the examine text further above.
	relay_efficiency = 0.85 + get_part_rating(/obj/item/stock_parts/capacitor) * 0.05

/obj/machinery/power/tesla_coil/relay/coil_act(power as num, explosive as num, current_jumps as num)
	var/diminishing_returns = 1 + ((current_jumps * 0.1)-0.1) //The more jumps, the less effective the amplifier is. At 10 jumps, it's only 1/2 as effective.
	var/power_relayed = ((power * relay_efficiency) / diminishing_returns)
	if(power_relayed < power && relay_efficiency >= 1)
		power_relayed = power
	flick("[icontype]hit", src)
	play_sfx(src, SFX_EFFECTS_LIGHTNINGSHOCK)
	tesla_zap(src, zap_range, power_relayed, current_jumps = current_jumps)

/obj/machinery/power/tesla_coil/relay/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		if(relay_efficiency == 1)
			. += span_info("This tesla coil will transfer power through it with no loss.")
		else
			. += span_info("This tesla coil will [relay_efficiency > 1 ? "amplify" : "reduce"] power transferring through it by [ abs(relay_efficiency - 1) * 100]%.")

CAPABILITIES(/obj/machinery/power/tesla_coil/splitter)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/tesla_coil))

/obj/machinery/power/tesla_coil/splitter
	name = "tesla prism coil"
	desc = "Acts as a multi-target distributor."
	icon_state = "prism0"
	icontype = "prism"


	power_loss = 2
	lossy_transfer = FALSE

	var/split_count = 1 as num

/obj/machinery/power/tesla_coil/splitter/RefreshParts()
	..()
	split_count = get_part_rating(/obj/item/stock_parts/capacitor)

/obj/machinery/power/tesla_coil/splitter/coil_act(power as num, explosive as num, current_jumps as num)
	var/power_per_bolt = power / (split_count + 1)
	var/power_produced = power_per_bolt / power_loss
	add_avail(power_produced * input_power_multiplier)
	flick("[icontype]hit", src)
	play_sfx(src, SFX_EFFECTS_LIGHTNINGSHOCK)
	for(var/i = 0, i < split_count, i++)
		tesla_zap(src, zap_range, power_per_bolt, current_jumps = current_jumps)

/obj/machinery/power/tesla_coil/splitter/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += span_info("This tesla coil will create [split_count + 1] bolts, with each containing [round(((1 / (split_count+1)) * 100), 0.1)]% of the original power.")

CAPABILITIES(/obj/machinery/power/tesla_coil/amplifier)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/tesla_coil))

/obj/machinery/power/tesla_coil/amplifier
	name = "tesla amplifier coil"
	desc = "Designed to amplify power moving through it rather than collecting it. Has diminishing returns the more relays the tesla bolt has passed through."
	icon_state = "amp0"
	icontype = "amp"


	var/amp_eff = 1.075 as num
	power_loss = 1

/obj/machinery/power/tesla_coil/amplifier/RefreshParts()
	..()
	var/cap_rating = get_part_rating(/obj/item/stock_parts/capacitor)
	var/cap_count = get_part_count(/obj/item/stock_parts/capacitor)
	amp_eff = 1.075 + (cap_rating * AMPLIFIER_STRENGTH) - (cap_count * AMPLIFIER_STRENGTH)
	input_power_multiplier = 1 //no mult for you

/obj/machinery/power/tesla_coil/amplifier/coil_act(power as num, explosive as num, current_jumps as num)
	var/diminishing_returns = 1 + ((current_jumps * 0.1)-0.1) //The more jumps, the less effective the amplifier is. At 10 jumps, it stops increasing power. Use something else!
	var/power_produced = ((power * amp_eff) / diminishing_returns)
	if(power_produced < power)
		power_produced = power //Don't let it reduce power. If the amp is worse than the original, just give them the original power.
	flick("[icontype]hit", src)
	play_sfx(src, SFX_EFFECTS_LIGHTNINGSHOCK)
	tesla_zap(src, zap_range, power_produced, current_jumps = current_jumps)

/obj/machinery/power/tesla_coil/amplifier/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += span_info("This tesla coil will amplify any power it receives by [round((((amp_eff) * 100) - 100), 0.1)]% of the original power when relaying it.")
		. += span_info("Every jump the tesla makes reduces the effectiveness of the amplifier by 10%, meaning at 10 jumps, it stops increasing power.")
		. += span_danger("This tesla coil will NOT produce produce energy.")

///BE WARNED, THIS THING CAN CAUSE MASSIVE LAG IF THE RANGE IS TOO HIGH
CAPABILITIES(/obj/machinery/power/tesla_coil/recaster)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/tesla_coil))

/obj/machinery/power/tesla_coil/recaster
	name = "tesla recaster coil"
	desc = "Extends the reach of the bolts."
	icon_state = "recaster0"
	icontype = "recaster"


	zap_range = 6

/obj/machinery/power/tesla_coil/recaster/RefreshParts()
	..()
	zap_range = 5 + get_part_rating(/obj/item/stock_parts/capacitor)

/obj/machinery/power/tesla_coil/recaster/coil_act(power as num, explosive as num, current_jumps as num)
	var/power_relayed = power / power_loss
	var/power_produced = power / (power_loss * 2)
	add_avail(power_produced*input_power_multiplier)
	flick("[icontype]hit", src)
	play_sfx(src, SFX_EFFECTS_LIGHTNINGSHOCK, extrarange = zap_range)
	tesla_zap(src, zap_range, power_relayed, current_jumps = current_jumps)

CAPABILITIES(/obj/machinery/power/tesla_coil/collector)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/tesla_coil))

/obj/machinery/power/tesla_coil/collector
	name = "tesla collector coil"
	desc = "Highly efficient power collection. Does not arc."
	icon_state = "collector0"
	icontype = "collector"


	power_loss = 1 //Doesn't lose power. Instead it uses collect_eff

	zap_range = 0

/obj/machinery/power/tesla_coil/collector/RefreshParts()
	..()
	input_power_multiplier = 0
	for(var/obj/item/stock_parts/capacitor/C in slot_contents(CONTAINER_SLOT_INTERNALS))
		input_power_multiplier += C.rating ** 2 //T1 = 200% T2 = 400% T3 = 900% T4 = 1600% T5 = 2500%
	if(input_power_multiplier == 1)
		input_power_multiplier = 2

/obj/machinery/power/tesla_coil/collector/coil_act(power as num, explosive as num, current_jumps as num)
	add_avail(power*input_power_multiplier)
	flick("[icontype]hit", src)
	play_sfx(src, SFX_EFFECTS_LIGHTNINGSHOCK)

/obj/machinery/power/grounding_rod
	name = "grounding rod"
	desc = "Keep an area from being fried from Edison's Bane."
	icon = 'icons/obj/tesla_engine/tesla_coil.dmi'
	icon_state = "grounding_rod0"
	anchored = FALSE
	density = TRUE

	can_buckle = TRUE

CAPABILITIES(/obj/machinery/power/grounding_rod)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/grounding_rod), maintenance_flags = MACHINE_MAINT_STANDARD_MOVABLE))
	configure(buckle_rules(lying = FALSE))
	climb()
	part_replacement()
	op("buckle", hand(), label("Buckle"), when(req_empty_hand()), when_proc(PROC_REF(grabbing)), wait(0), then(PROC_REF(buckle_pulled)))

/obj/machinery/power/grounding_rod/proc/grabbing(datum/act/op/A) as num
	return tesla_buckle_grabbing(A)

/// A grab-intent hand buckles whoever the actor is pulling to it.
/obj/machinery/power/grounding_rod/proc/buckle_pulled(datum/act/op/A) as num
	user_buckle_mob(A.actor?.pulling_target(), A.actor)
	return OP_OK

/obj/machinery/power/grounding_rod/examine(user /*: /mob */)
	. = ..()
	if(anchored)
		. += span_notice("It has been securely bolted down and is ready for operation.")
	else
		. += span_warning("It is not secured!")

/obj/machinery/power/grounding_rod/draw(datum/look/look)
	..()
	look.state("grounding_rod[panel_open ? "_open" : ""][anchored]")

//Mapspawn variants of each.
/obj/machinery/power/tesla_coil/pre_mapped
	anchored = TRUE


/obj/machinery/power/tesla_coil/relay/pre_mapped
	anchored = TRUE


/obj/machinery/power/tesla_coil/splitter/pre_mapped
	anchored = TRUE


/obj/machinery/power/tesla_coil/amplifier/pre_mapped
	anchored = TRUE


/obj/machinery/power/tesla_coil/recaster/pre_mapped
	anchored = TRUE


/obj/machinery/power/tesla_coil/collector/pre_mapped
	anchored = TRUE


/obj/machinery/power/grounding_rod/pre_mapped
	anchored = TRUE


#undef AMPLIFIER_STRENGTH
