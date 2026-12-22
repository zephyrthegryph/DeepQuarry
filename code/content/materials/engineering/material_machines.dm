/// Physical material workshop. Inputs and outputs are always ordinary material
/// stacks; machines never expose a bespoke batch carrier or workpiece item.

/datum/material_batch/proc/dominant_color() as text
	var/datum/material/dominant
	var/dominant_amount = 0
	for(var/material_name in composition)
		if(LAZYACCESS(composition, material_name) > dominant_amount && get_material_by_name(material_name))
			dominant = get_material_by_name(material_name)
			dominant_amount = LAZYACCESS(composition, material_name)
	return dominant?.icon_colour || "#8b8b8b"

/proc/material_batch_absorb_sheet(datum/material_batch/batch, obj/item/stack/material/stack) as num
	if(!istype(batch) || !istype(stack) || !stack.material || stack.amount < 1 || batch.amount >= MATERIAL_SCIENCE_MAX_BATCH)
		return FALSE
	stack.ensure_traces()
	if(istype(stack.material, /datum/material/processed_alloy))
		var/obj/item/stack/material/processed_alloy/processed_stack = stack
		var/datum/material_batch/source = processed_stack.physical_batch()
		for(var/component in source.composition)
			var/per_sheet = LAZYACCESS(source.composition, component) / max(source.amount, 1)
			if(get_material_by_name(component))
				batch.add_material(component, per_sheet)
			else
				LAZYSET(batch.composition, component, (LAZYACCESS(batch.composition, component) || 0) + per_sheet)
		// Reclaimed stock offsets part of its fresh-feedstock cost. Coatings and
		// field treatments are deliberately destroyed by remelting, but the
		// recovered metal is now economically and contractually traceable.
		batch.record_recovery(max(0.1, source.unit_production_cost() * 0.5))
		var/log_line = "remelted reclaimed [source.display_name()]"
		LAZYADD(batch.process_history, log_line)
	else
		batch.add_material(stack.material.name, 1)
		for(var/trace_id in stack.trace_amounts)
			var/per_sheet = stack.trace_amounts[trace_id] / max(stack.amount, 1)
			if(per_sheet > 0)
				batch.add_substance(trace_id, per_sheet, 0)
	stack.use(1)
	batch.recalculate()
	return TRUE

/proc/replace_processed_stack(obj/item/stack/material/old_stock, datum/material_batch/new_batch, atom/location) as /obj/item/stack/material/processed_alloy
	if(!istype(old_stock) || !istype(new_batch))
		return null
	var/amount = old_stock.get_amount()
	var/obj/item/stack/material/processed_alloy/replacement = processed_spawn_stack(get_turf(location || old_stock), new_batch, amount)
	// What a treatment leaves of the stock traces is still what the spectrometer read, unless the treatment changed them.
	if(replacement && old_stock.assayed && istype(old_stock, /obj/item/stack/material/processed_alloy))
		var/obj/item/stack/material/processed_alloy/old_processed = old_stock
		replacement.assayed = old_processed.physical_batch()?.trace_signature() == new_batch.trace_signature()
	replaced_by(old_stock, replacement)
	return replacement

/obj/machinery/material_furnace
	name = "controlled-atmosphere alloy furnace"
	desc = "A sealed furnace for melting, alloying, and heat-treating material sheets. Click it to fire a loaded charge or collect its finished alloy."
	icon = 'icons/obj/props/decor.dmi'
	icon_state = "nt_cruciforge"
	anchored = TRUE
	density = TRUE
	use_power = USE_POWER_IDLE
	var/list/feedstock //: list(/obj/item/stack/material)
	var/list/carbon_feed //: list(/obj/item/ore)
	var/tmp/obj/item/stack/material/processed_alloy/output_stock
	var/firing = FALSE as num
	var/datum/gas_mixture/chamber_air


// The unfired charge sits in the furnace's contents until it is fired or unloaded.

CAPABILITIES(/obj/machinery/material_furnace)
	setup(PROC_REF(machinery_material_furnace_setup))
	configure(uses_power(idle = 20, active = 5000))
	ref_one(nameof(output_stock), /obj/item/stack/material/processed_alloy)
	reagents(120)
	owns_one(nameof(chamber_air), /datum/gas_mixture)
	op("load_stock", item(/obj/item/stack/material), priority(OP_PRIORITY_DEFAULT - 1), label("Load material"), needs(req(PROC_REF(can_load_stock_holds))), then(PROC_REF(interaction_load_stock)))
	op("load_carbon", item(/obj/item/ore/coal), priority(OP_PRIORITY_DEFAULT - 1), label("Add carbon"), then(PROC_REF(interaction_load_carbon)))
	op("mist_catalogue", menu(button = "Mist discoveries"), label("Mist discoveries"), needs(req_adjacent(), req_capable(), req(PROC_REF(mist_catalogue_ready))), asks(/datum/prompt/choice, fields = list("title" = "Mist discoveries", "question" = "Choose a formula to review.", "choices" = computed(PROC_REF(mist_choices))), step = "formula"), then(PROC_REF(review_mist)))
	op("synthesize_mist", menu(button = "Synthesize mist"), label("Synthesize mist"), needs(req_adjacent(), req_capable(), req(PROC_REF(mist_refusal))), then(PROC_REF(synthesize_mist)))
	op("transfer_gas", item(/obj/item/tank), priority(OP_PRIORITY_DEFAULT - 1), label("Transfer gas"), then(PROC_REF(interaction_transfer_gas)))
	op("transfer_reagents", item(/obj/item/reagent_containers), priority(OP_PRIORITY_DEFAULT - 1), label("Pour"), then(PROC_REF(interaction_transfer_reagents)))
	op("eject_contents", inputs(hand(), menu()), ungated(), answers(INTENT_EJECT), label("Eject contents"), needs(req_adjacent(), req_capable(), req_is(nameof(firing), FALSE, because = MSG(material_furnace/firing)), req(PROC_REF(can_eject_contents_holds))), begins(MSG(material_furnace/opening)), wait(1 SECOND), then(PROC_REF(eject_contents_done)))
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), needs(req(PROC_REF(can_use_furnace_holds))), then(PROC_REF(interaction_use)))
	owns_many(nameof(feedstock), on_destroy = ON_DESTROY_CONTAINED)
	owns_many(nameof(carbon_feed), on_destroy = ON_DESTROY_CONTAINED)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/machine/material_furnace))

DECLARE_GAS(/obj/machinery/material_furnace, "chamber_air", 500, T20C, null)

/obj/machinery/material_furnace/proc/machinery_material_furnace_setup() as null
	var/turf/furnace_turf = get_turf(src)
	var/datum/gas_mixture/environment = furnace_turf?.return_air()
	if(environment)
		chamber_air.copy_from(environment)

/obj/machinery/material_furnace/examine(mob/user)
	. = ..()
	. += span_notice("Loaded stock: [LAZYLEN(feedstock)] stack(s); chemical medium: [round(reagents?.total_volume || 0, 0.1)]u.")
	. += span_notice("Pour two to four ingredients in whole units, then choose Synthesize mist. Try water with cleaner for a settling wash or luminol for a glowing cloud. Use a low-pressure tank to draw gas, or fire stock to capture its additives.")
	var/list/preview = mist_charge()
	if(preview)
		. += span_notice("Charge: [preview["name"]]. Settles below [round(preview["dewpoint"], 0.1)] K. [isnull(GAS_IDX(preview["key"])) ? "New formula" : "Known formula"].")
	if(chamber_air)
		var/list/gases = chamber_air.get_gases()
		for(var/gas in gases)
			if(istext(gas) && gas_recipe(gas))
				. += span_notice("[GLOB.gas_data.name[gas]]: [round(gases[gas], 0.01)] mol")
	if(output_stock())
		. += span_notice("Finished alloy is ready. Click the furnace to collect it.")
	else if(LAZYLEN(feedstock))
		. += span_notice("The charge is ready. Click to fire it, or use Eject contents to unload it.")
	if(chamber_air)
		. += span_notice("Chamber: [round(chamber_air.return_pressure(), 0.1)] kPa at [round(chamber_air.return_temperature(), 0.1)] K.")

/// Requirement: can_load_stock returns null to allow, or a refusal reason.
/obj/machinery/material_furnace/proc/can_load_stock_holds(datum/act/op/A) as text
	var/obj/item/stack/material/typed_held = A.held
	return can_load_stock(A.actor, src, typed_held)

MSG_DEF(material_furnace/opening, span_notice("You begin opening %T%."), span_notice("%U% begins opening %T%."))
MSG_DEF_SELF(material_furnace/firing, "the sealed furnace can't be opened while firing")

/// Requirement: can_eject_contents returns null to allow, or a refusal reason.
/obj/machinery/material_furnace/proc/can_eject_contents_holds(datum/act/op/A) as text
	return can_eject_contents(A.actor, src, A.held)

/// Requirement: can_use_furnace returns null to allow, or a refusal reason.
/obj/machinery/material_furnace/proc/can_use_furnace_holds(datum/act/op/A) as text
	return can_use_furnace(A.actor, src, A.held)

/// Requirement: TRUE, or why this stack can't be loaded now.
/obj/machinery/material_furnace/proc/can_load_stock(mob/user, atom/target, obj/item/stack/material/held) as text
	if(firing || output_stock())
		return "the furnace must be idle and its output removed first"
	if(istype(held) && held.uses_charge)
		return "[held] is drawn from a matter synthesiser and can't be charged into the furnace as physical stock"
	return null

/obj/machinery/material_furnace/proc/interaction_load_stock(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/stack/material/stock = A.held
	if(!move_into(src, nameof(src.feedstock), stock, user)) // the user is told why
		return OP_OK
	act_message(user, src, others = span_notice("%U% loads [stock] into %T%."))
	return OP_OK

/obj/machinery/material_furnace/proc/interaction_load_carbon(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/item = A.held
	if(firing || output_stock())
		return OP_OK
	if(!move_into(src, nameof(src.carbon_feed), item, user)) // the user is told why
		return OP_OK
	act_message(user, src, others = span_notice("%U% adds carbon to %T%'s charge."))
	return OP_OK

/obj/machinery/material_furnace/proc/interaction_transfer_gas(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tank/tank = A.held
	if(firing)
		return OP_OK
	var/from_tank = tank.air_contents?.return_pressure() > chamber_air.return_pressure()
	var/datum/gas_mixture/charge = from_tank ? tank.air_contents?.remove(5) : chamber_air.remove(5)
	if(charge)
		if(from_tank)
			chamber_air.merge(charge)
		else
			tank.air_contents.merge(charge)
		consumed(charge, src)
		act_message(user, src, others = span_notice("%U% transfers gas [from_tank ? "from [tank] into" : "from %T% into"] the furnace chamber."))
	return OP_OK

/obj/machinery/material_furnace/proc/interaction_transfer_reagents(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/reagent_containers/container = A.held
	if(container.reagents?.total_volume)
		var/transferred = container.reagents.trans_to(src, min(10, container.reagents.total_volume))
		if(transferred)
			to_chat(user, span_notice("You pour [round(transferred, 0.1)] units from [container] into the furnace chamber."))
			return OP_OK
	return OP_DECLINE

/// Requirement: TRUE when there is output to take or a charge that can be fired, else why not.
/obj/machinery/material_furnace/proc/can_use_furnace(mob/user, atom/target, obj/item/held) as text
	if(output_stock() && !firing)
		return null
	if(firing)
		return "the furnace is still firing"
	if(!LAZYLEN(feedstock) && !polymer_recipe_loaded(src))
		return "the furnace is empty; load material sheets, or the units of a polymer, before firing it"
	if(!operable())
		return "the furnace has no power or requires repairs"
	return null

/obj/machinery/material_furnace/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	if(output_stock() && !firing)
		var/obj/item/stack/material/processed_alloy/finished = output_stock()
		rel_clear(src, nameof(output_stock))
		finished.forceMove(user.drop_location())
		user.put_in_hands(finished)
		act_message(user, src, others = span_notice("%U% removes [finished] from %T%'s output tray."))
		return OP_OK
	set_firing(TRUE)
	set_icon_state("nt_cruciforge_work")
	var/ignition_energy = use_power_oneoff(power_of(src).active * 6)
	heat_add(chamber_air, ignition_energy, HEAT_SOURCE_DEVICE)
	for(var/step in 1 to 3)
		chamber_air.react()
	set_glow(src, GLOW(3, 3, "#ff7b22"))
	visible_message(span_notice("[src] seals its chamber and begins heating the charge."))
	after(src, 6 SECONDS, PROC_REF(finish_firing), key = "firing_timer")
	return OP_OK

/// Requirement: TRUE, or why there is nothing to eject.
/obj/machinery/material_furnace/proc/can_eject_contents(mob/user, atom/target, obj/item/held) as text
	if(!output_stock() && !LAZYLEN(feedstock) && !LAZYLEN(carbon_feed))
		return "the furnace is empty"
	return null

/obj/machinery/material_furnace/proc/eject_contents_done(datum/act/op/A) as null
	var/mob/user = A.actor
	if(firing)
		return
	if(output_stock())
		var/obj/item/stack/material/processed_alloy/finished = output_stock()
		rel_clear(src, nameof(output_stock))
		finished.forceMove(user.drop_location())
		user.put_in_hands(finished)
		act_message(user, src, MSG_SELF(span_notice("You remove [finished] from %T%'s output tray.")), \
			MSG_OTHERS(span_notice("%U% removes [finished] from %T%'s output tray.")))
	if(LAZYLEN(feedstock) || LAZYLEN(carbon_feed))
		unload_charge(user)

/obj/machinery/material_furnace/proc/finish_firing() as null
	set_firing(FALSE)
	set_icon_state("nt_cruciforge")
	set_glow(src, GLOW(0, null, null))
	// A charge that is the makings of a polymer (the units of one in the medium, or sheets of cellulose with nitric acid, or aramid in nitrogen) is polymerised, not alloyed.
	var/datum/polymer_recipe/polymer = polymer_recipe_for(src)
	if(polymer)
		polymerise(polymer)
		return
	var/datum/material_batch/batch
	var/heat_treatment = FALSE
	if(LAZYLEN(feedstock) == 1 && !LAZYLEN(carbon_feed) && !reagents?.total_volume)
		var/obj/item/stack/material/processed_alloy/existing_stock = feedstock[1]
		if(istype(existing_stock) && istype(existing_stock.material, /datum/material/processed_alloy))
			heat_treatment = TRUE
			batch = existing_stock.physical_batch().copy_batch()
			consumed(existing_stock, src)
	if(!batch)
		batch = new
	for(var/obj/item/stack/material/stock as anything in feedstock)
		if(QDELETED(stock))
			continue
		while(stock && !QDELETED(stock) && stock.get_amount() && batch.amount < MATERIAL_SCIENCE_MAX_BATCH)
			// absorb_sheet refuses stacks with no material / no sheets; without
			// this break such a stack would spin forever.
			if(!material_batch_absorb_sheet(batch, stock))
				break
		if(!QDELETED(stock) && stock.get_amount())
			stock.forceMove(get_turf(src))
	rel_take_all(src, nameof(feedstock))
	var/coal_fed = 0
	for(var/obj/item/ore/coal in carbon_feed)
		batch.add_substance(REAGENT_ID_CARBON, 4 * MATERIAL_SHEETS_PER_REAGENT_UNIT, 0.5, MATERIAL_COST_CHEMICALS)
		coal_fed++
		consumed(coal, src)
	rel_take_all(src, nameof(carbon_feed))
	if(!batch.amount)
		spent(batch)
		return
	capture_mist()
	process_chemistry(batch)
	apply_real_atmosphere(batch)
	// Coal in the charge is smelting: the carbon takes the oxide out (reduce, down to the oxide's floor).
	if(coal_fed)
		batch.refine_by_process(CHEM_PROCESS_REDUCE)
	// A hotter chamber gives the charge what it can: the two meet at their common temperature (it was the chamber's temperature for free).
	if(chamber_air.return_temperature() > batch.temperature())
		heat_equalize(chamber_air, HEAT_STORE(batch.ensure_heat_store()))
	var/target_temperature = batch.melting_temperature() * (heat_treatment ? 0.7 : 1.05)
	var/heating_energy = max(0, target_temperature - batch.temperature()) * batch.thermal_capacity()
	var/supplied_energy = use_power_oneoff(heating_energy)
	batch.add_batch_heat(supplied_energy, HEAT_SOURCE_DEVICE)
	batch.record_electricity(supplied_energy)
	if(heat_treatment && batch.phase == MATERIAL_PHASE_SOLID)
		if(!batch.apply_process(MATERIAL_PROCESS_SOLUTION_TREAT))
			visible_message(span_warning("[src] could not complete the heat treatment. The stock remains recoverable."))
			rel_set(src, nameof(output_stock), processed_spawn_stack(get_turf(src), batch, batch.amount))
			spent(batch)
			return
	else
		if(!batch.apply_process(MATERIAL_PROCESS_MELT) || !batch.apply_process(MATERIAL_PROCESS_HOMOGENIZE) || !batch.apply_process(MATERIAL_PROCESS_CAST))
			visible_message(span_warning("[src] could not fully melt and combine the charge. The material remains recoverable."))
			rel_set(src, nameof(output_stock), processed_spawn_stack(get_turf(src), batch, batch.amount))
			spent(batch)
			return
	rel_set(src, nameof(output_stock), processed_spawn_stack(get_turf(src), batch, max(1, round(batch.amount))))
	if(output_stock())
		output_stock().forceMove(src)
	visible_message(span_notice("[src] finishes firing. The completed alloy is ready to collect."))
	spent(batch)

/// Every reagent in the medium goes into the melt as a substance with an amount (up to 6 units each), by the vocabulary the chemistry and the materials share
/// (melt_trace_of()): a reagent that is a trace, a contaminant that maps to one, an organic that chars to carbon, slag; one that boils below the melt leaves as a vapour.
/// An acid wash (sulfuric or polytrifluoric, 5 units or more) strips the leachable traces. A flux (limestone or soda ash, 5 units or more) is the displace step: it
/// skims the slag and the silica off, down to their floor; an electrolyte (a metal salt, 5 units or more) with the power for it is the electrolyse step, the electrorefining
/// of the lead and the alkali.
/obj/machinery/material_furnace/proc/process_chemistry(datum/material_batch/batch) as null
	if(!reagents?.total_volume)
		return
	var/acid = reagents.get_reagent_amount(REAGENT_ID_SACID) + reagents.get_reagent_amount(REAGENT_ID_PACID)
	var/flux = reagents.get_reagent_amount(REAGENT_ID_CALCIUMCARBONATE) + reagents.get_reagent_amount(REAGENT_ID_SODAASH)
	var/electrolyte = reagents.get_reagent_amount(REAGENT_ID_IRONSALT) + reagents.get_reagent_amount(REAGENT_ID_COPPERSALT) + reagents.get_reagent_amount(REAGENT_ID_LITHIUMSALT)
	for(var/datum/reagent/reagent in reagents.reagent_list)
		if(reagent.id in list(REAGENT_ID_SACID, REAGENT_ID_PACID, REAGENT_ID_CALCIUMCARBONATE, REAGENT_ID_SODAASH, REAGENT_ID_IRONSALT, REAGENT_ID_COPPERSALT, REAGENT_ID_LITHIUMSALT))
			continue
		var/units = min(reagent.volume, 6)
		if(units < 2 && !(reagent.id in list(REAGENT_ID_CARBON, REAGENT_ID_SILICON)))
			continue
		var/sheets = units * MATERIAL_SHEETS_PER_REAGENT_UNIT
		var/unit_cost = max(reagent.supply_conversion_value, 0.05)
		if(get_material_by_name(reagent.id))
			batch.add_material(reagent.id, sheets)
			continue
		var/list/melt = melt_trace_of(reagent.id)
		if(!melt)
			material_log("[REF(batch)] [reagent.id] ([round(units, 0.1)]u) boiled off in the melt")
			continue
		batch.add_substance(melt[1], sheets * melt[2], unit_cost, MATERIAL_COST_CHEMICALS)
		material_log("[REF(batch)] [reagent.id] ([round(units, 0.1)]u) went into the melt as [melt[1]] ([round(sheets * melt[2], 0.001)] sheets)")
	if(acid >= 5)
		batch.strip_traces(TRUE)
		batch.refine(min(round(acid / 2), 12))
	if(flux >= 5)
		batch.refine_by_process(CHEM_PROCESS_DISPLACE)
	if(electrolyte >= 5)
		var/supplied = use_power_oneoff(MATERIAL_ELECTROREFINE_ENERGY)
		if(supplied >= MATERIAL_ELECTROREFINE_ENERGY * 0.9)
			batch.record_electricity(supplied)
			batch.refine_by_process(CHEM_PROCESS_ELECTROLYSE)
		else
			material_log("[REF(batch)] electrorefining stopped: the furnace could not supply the current ([round(supplied)] of [MATERIAL_ELECTROREFINE_ENERGY] J)")
	var/log_line = "chemically treated in [round(reagents.total_volume, 0.1)]u medium"
	LAZYADD(batch.process_history, log_line)
	reagents.clear_reagents()

/obj/machinery/material_furnace/proc/apply_real_atmosphere(datum/material_batch/batch) as null
	var/pressure = chamber_air.return_pressure()
	if(pressure < 20)
		// A hard vacuum draws dissolved gas and oxide out of the melt, down to their floors, and leaves it cleaner.
		batch.strip_traces(FALSE)
		batch.refine(4)
	var/oxygen = chamber_air.get_moles(/datum/gas/oxygen)
	if(oxygen >= MATERIAL_ROAST_OXYGEN && pressure >= 50)
		// An oxygen-rich chamber roasts the sulfur and carbon off (the oxidise step); ordinary air is too thin for it.
		var/roast_used = min(oxygen, MATERIAL_ROAST_OXYGEN * 0.1)
		chamber_air.adjust_moles(/datum/gas/oxygen, -roast_used)
		batch.refine_by_process(CHEM_PROCESS_OXIDISE)
	var/hydrogen = chamber_air.get_moles(/datum/gas/hydrogen)
	if(hydrogen > 0.05)
		var/used = min(hydrogen, 0.08 * clamp(pressure / ONE_ATMOSPHERE, 0, 5))
		batch.add_substance("hydrogen", used * 0.5, 0, MATERIAL_COST_MEDIA)
		chamber_air.adjust_moles(/datum/gas/hydrogen, -used)
	var/phoron = chamber_air.get_moles(/datum/gas/plasma)
	if(phoron > 0.05)
		var/used = min(phoron, 0.025)
		batch.add_substance("phoron gas", used * 8, 3, MATERIAL_COST_CHEMICALS)
		chamber_air.adjust_moles(/datum/gas/plasma, -used)
	batch.recalculate()

/obj/machinery/material_furnace/proc/unload_charge(mob/user) as num
	if(firing || output_stock())
		return FALSE
	for(var/obj/item/stack/material/stock as anything in feedstock)
		stock.forceMove(user.drop_location())
	rel_take_all(src, nameof(feedstock))
	for(var/obj/item/ore/coal as anything in carbon_feed)
		coal.forceMove(user.drop_location())
	rel_take_all(src, nameof(carbon_feed))
	act_message(user, src, others = span_notice("%U% unloads the unfired charge from %T%."))
	return TRUE

/obj/structure/material_anvil
	name = "materials anvil"
	desc = "A heavy anvil for forging hot alloy stock. Place an alloy on it, then strike it with a hammer."
	icon = 'icons/obj/props/fantasy.dmi'
	icon_state = "anvil"
	anchored = TRUE
	density = TRUE
	var/tmp/obj/item/stack/material/processed_alloy/stock

/// Old attackby.
/obj/structure/material_anvil/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/item = A.held
	if(istype(item, /obj/item/stack/material/processed_alloy))
		if(stock())
			to_chat(user, span_warning("There is already stock on [src]."))
			return OP_PASS
		var/obj/item/stack/material/processed_alloy/incoming = item
		if(!istype(incoming.material, /datum/material/processed_alloy))
			to_chat(user, span_warning("[incoming] is not processed stock."))
			return OP_PASS
		if(!user.drop_from_inventory(incoming))
			return OP_PASS
		incoming.forceMove(src)
		rel_set(src, nameof(stock), incoming)
		return OP_PASS
	if(istype(item, /obj/item/melee/hammer) && stock())
		var/datum/material_batch/batch = stock().physical_batch().copy_batch()
		if(!batch.apply_process(MATERIAL_PROCESS_FORGE))
			to_chat(user, span_warning("The stock is outside its forging range; heat it in the alloy furnace first."))
			consumed(batch, src)
			return OP_PASS
		var/obj/item/stack/material/processed_alloy/replacement = replace_processed_stack(stock(), batch, src)
		rel_set(src, nameof(stock), replacement)
		stock().forceMove(src)
		consumed(batch, src)
		act_message(user, null, others = span_notice("%U% works the alloy under the hammer, refining its shape and internal structure."))
		return OP_PASS
	return OP_DECLINE

CAPABILITIES(/obj/structure/material_anvil)
	ref_one(nameof(stock), /obj/item/stack/material/processed_alloy)
	op("hand", hand(), label("Use"), then(PROC_REF(interaction_hand)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))

/// Old attack_hand.
/obj/structure/material_anvil/proc/interaction_hand(datum/act/op/A) as num
	if(!stock())
		return OP_DECLINE
	stock().forceMove(get_turf(src))
	rel_clear(src, nameof(stock))
	return TRUE

/obj/structure/bed/bath/material_treatment
	name = "material treatment bath"
	desc = "A treatment bath for quenching hot alloys or cleaning them with acid. Fill it with a suitable liquid, then apply the alloy stock."
	icon_state = "bath_off"
	anchored = TRUE

CAPABILITIES(/obj/structure/bed/bath/material_treatment)
	configure(reagents(volume = 200))
	op("material_treatment_interaction_item", item(/obj/item/stack/material/processed_alloy), priority(OP_PRIORITY_DEFAULT - 1), label("Treat alloy"), then(PROC_REF(material_treatment_interaction_item)))

/// Requirement: the bath holds some treatment medium.
/obj/structure/bed/bath/material_treatment/proc/has_medium(mob/user, atom/target, obj/item/held) as num
	return reagents?.total_volume ? TRUE : FALSE

/// Old attackby.
/obj/structure/bed/bath/material_treatment/proc/material_treatment_interaction_item(datum/act/op/A) as num
	var/refusal = has_medium(A.actor, src, A.held)
	if(refusal != TRUE)
		if(istext(refusal))
			to_chat(A.actor, span_warning(refusal))
		return OP_DECLINE
	var/mob/user = A.actor
	var/obj/item/item = A.held
	var/obj/item/stack/material/processed_alloy/stock = item
	var/datum/material_batch/batch = stock.physical_batch().copy_batch()
	var/required_medium = max(2, stock.get_amount() * 2)
	if(reagents.total_volume < required_medium)
		to_chat(user, span_warning("Treating [stock.get_amount()] sheets requires at least [required_medium] units of medium."))
		consumed(batch, user)
		return OP_PASS
	var/acid = reagents.get_reagent_amount(REAGENT_ID_SACID) + reagents.get_reagent_amount(REAGENT_ID_PACID)
	var/process_succeeded
	var/process_description
	if(acid >= required_medium * 0.5)
		process_succeeded = batch.apply_process(MATERIAL_PROCESS_PURIFY)
		process_description = "acid-cleans"
	else
		var/quench_option = "water"
		if(reagents.get_reagent_amount(REAGENT_ID_FROSTOIL) + reagents.get_reagent_amount(REAGENT_ID_COOLANT) >= required_medium * 0.5)
			quench_option = "cryo"
		else if(reagents.get_reagent_amount(REAGENT_ID_OIL) + reagents.get_reagent_amount(REAGENT_ID_COOKINGOIL) >= required_medium * 0.5)
			quench_option = "oil"
		process_succeeded = batch.apply_process(MATERIAL_PROCESS_QUENCH, quench_option)
		process_description = "[quench_option]-quenches"
	if(!process_succeeded)
		to_chat(user, span_warning("The stock is not hot and solution-treated enough to quench. Heat-treat it in the alloy furnace first."))
		consumed(batch, user)
		return OP_PASS
	var/obj/item/stack/material/processed_alloy/replacement = replace_processed_stack(stock, batch, user.drop_location())
	user.put_in_hands(replacement)
	reagents.remove_any(required_medium)
	consumed(batch, user)
	act_message(user, src, others = span_notice("%U% [process_description] [stock] in %T%."))
	return OP_PASS

/// Old attackby: surface treatments and measurements; anything else falls through as its ..() did.
/obj/item/stack/material/processed_alloy/proc/processed_alloy_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/item = A.held
	if(!istype(material, /datum/material/processed_alloy))
		return OP_DECLINE
	var/datum/material_batch/batch = physical_batch().copy_batch()
	var/changed = FALSE
	if(istype(item, /obj/item/slime_extract))
		var/obj/item/slime_extract/extract = item
		if(!extract.uses)
			spent(batch)
			return OP_DECLINE
		var/layer
		if(istype(extract, /obj/item/slime_extract/blue))
			layer = MATERIAL_SURFACE_SLIME_CRYO
		else if(istype(extract, /obj/item/slime_extract/yellow))
			layer = MATERIAL_SURFACE_SLIME_CONDUCTIVE
		else if(istype(extract, /obj/item/slime_extract/orange))
			layer = MATERIAL_SURFACE_SLIME_THERMAL
		else if(istype(extract, /obj/item/slime_extract/purple))
			layer = MATERIAL_SURFACE_SLIME_CATALYTIC
		else if(istype(extract, /obj/item/slime_extract/silver))
			layer = MATERIAL_SURFACE_SLIME_CORROSION
		else if(istype(extract, /obj/item/slime_extract/metal))
			layer = MATERIAL_SURFACE_SLIME_METAL
		else if(istype(extract, /obj/item/slime_extract/bluespace))
			layer = MATERIAL_SURFACE_SLIME_BLUESPACE
		else
			to_chat(user, span_warning("[extract] cannot form a stable engineering surface on this stock."))
			spent(batch)
			return OP_DECLINE
		batch.add_surface_layer(layer, 35, "[extract.name] matrix", 4)
		extract.uses--
		changed = TRUE
	else if(istype(item, /obj/item/ore/coal))
		batch.add_surface_layer(MATERIAL_SURFACE_CARBON, 35, "carbon", 3)
		consume(item, user)
		changed = TRUE
	else if(istype(item, /obj/item/analyzer))
		var/list/trace_lines /*: list(text) */ = assay(user)
		to_chat(user, span_notice("Spectrometry: composition [json_encode(batch.bulk_composition())]; quality [100 - batch.flaws]%; temper [round(batch.temper)]; [length(trace_lines) ? "traces [jointext(trace_lines, "; ")]" : "no traces"]."))
		var/list/certification /*: list(text = null|num|text) */ = batch.evidence_context("physical analyzer assay")
		certification["amount"] = get_amount()
		certification["material_lot_id"] = copytext(batch.fingerprint(), 1, 9)
		certification["actor_account"] = contract_account_for_mob(user)?.account_number
		emit_contract_event(CONTRACT_EVENT_MATERIAL_CERTIFIED, certification, "material-certification:[REF(src)]:[world.time]", src, user)
		to_chat(user, span_notice("The analyzer records a traceable qualification for batch [copytext(batch.fingerprint(), 1, 9)]."))
	else if(item.has_tool_quality(TOOL_MULTITOOL))
		to_chat(user, span_notice("The stock measures [batch.conductivity]% relative conductivity and [100 - batch.flaws]% lattice quality."))
	if(changed)
		var/obj/item/stack/material/processed_alloy/replacement = replace_processed_stack(src, batch, user.drop_location())
		user.put_in_hands(replacement)
	spent(batch)
	if(changed)
		return OP_PASS
	return OP_DECLINE

/// Emitter fire is the accessible pulse-treatment route. Receptive crystal
/// lattices retain part of the shot; ordinary stock simply becomes hot.
/obj/item/stack/material/processed_alloy/bullet_act(obj/item/projectile/projectile, def_zone as text)
	if(!istype(projectile, /obj/item/projectile/beam/emitter))
		return ..()
	var/datum/material_batch/batch = physical_batch()?.copy_batch()
	if(!batch)
		return ..()
	var/beam_energy = max(projectile.damage, 1) * 100
	batch.add_batch_heat(beam_energy * 0.65, HEAT_SOURCE_WEAPON)
	batch.record_electricity(beam_energy)
	var/crystal_fraction = ((LAZYACCESS(batch.composition, MAT_GLASS) || 0) + (LAZYACCESS(batch.composition, MAT_QUARTZ) || 0) + (LAZYACCESS(batch.composition, MAT_DIAMOND) || 0) + (LAZYACCESS(batch.composition, MAT_VOLTAIC_CRYSTAL) || 0)) / max(batch.amount, 1)
	if(crystal_fraction >= 0.1 && batch.conductivity >= 25)
		var/strength = clamp(round(projectile.damage / 5), 2, 20)
		batch.add_field_treatment(MATERIAL_FIELD_EMITTER, strength)
		batch.add_field_treatment(MATERIAL_FIELD_ENERGY_STORAGE, round(strength * crystal_fraction))
		visible_message(span_notice("[src] catches the beam in a bright internal lattice; light continues to crawl through it after the shot."))
	else
		visible_message(span_warning("[src] flashes red-hot under the emitter beam."))
	var/old_pixel_x = pixel_x
	var/old_pixel_y = pixel_y
	var/obj/item/stack/material/processed_alloy/replacement = replace_processed_stack(src, batch, get_turf(src))
	if(replacement)
		replacement.set_pixel_x(old_pixel_x)
		replacement.set_pixel_y(old_pixel_y)
	destroyed(batch, null, BRUTE)
	return 0

/obj/machinery/particle_smasher/proc/try_material_stock_conditioning() as num
	if(energy < 350 || !istype(target, /obj/item/stack/material/processed_alloy))
		return FALSE
	var/obj/item/stack/material/processed_alloy/stock = target
	var/datum/material_batch/batch = stock.physical_batch().copy_batch()
	var/strength = clamp(round(energy / 20), 10, 60)
	batch.add_field_treatment(MATERIAL_FIELD_PARTICLE, strength)
	var/crystal_fraction = ((LAZYACCESS(batch.composition, MAT_GLASS) || 0) + (LAZYACCESS(batch.composition, MAT_QUARTZ) || 0) + (LAZYACCESS(batch.composition, MAT_DIAMOND) || 0) + (LAZYACCESS(batch.composition, MAT_VOLTAIC_CRYSTAL) || 0) + (LAZYACCESS(batch.composition, MAT_LUMEN_CRYSTAL) || 0)) / max(batch.amount, 1)
	if(crystal_fraction >= 0.1 && batch.conductivity >= 25)
		batch.add_field_treatment(MATERIAL_FIELD_ENERGY_STORAGE, round(strength * crystal_fraction))
	if(batch.strength >= 45 && batch.toughness >= 25)
		batch.add_field_treatment(MATERIAL_FIELD_RADIATION_HARDENED, round(strength * 0.6))
		batch.refine(round(strength / 10))
	batch.refine(round(strength / 8))
	batch.record_electricity(300)
	batch.recalculate()
	rel_set(src, nameof(target), replace_processed_stack(stock, batch, src))
	set_energy(max(0, energy - 300))
	spent(batch)
	return TRUE

/obj/item/circuitboard/machine/material_furnace
	name = T_BOARD("controlled-atmosphere alloy furnace")
	build_path = /obj/machinery/material_furnace
	board_type = new /datum/frame/frame_types/machine
	req_components = list(/obj/item/stock_parts/matter_bin = 2, /obj/item/stock_parts/manipulator = 1, /obj/item/stock_parts/micro_laser = 2)

/datum/design_techweb/board/material_furnace
	SET_CIRCUIT_DESIGN_NAMEDESC("controlled-atmosphere alloy furnace")
	id = "board_material_furnace"
	build_path = /obj/item/circuitboard/machine/material_furnace
	category = list(RND_CATEGORY_COMPUTER + RND_SUBCATEGORY_MACHINE_RESEARCH)
	departmental_flags = DEPARTMENT_BITFLAG_SCIENCE | DEPARTMENT_BITFLAG_ENGINEERING


/// Applies production treatments instantly for isolated testing. The target is
/// still replaced through the normal processed-stack path, exercising material
/// registration and every downstream consumer exactly as gameplay does.
ADMIN_VERB(debug_apply_material_treatment, R_DEBUG, "Apply Material Treatment", "Apply a material treatment to held or nearby alloy sheets for testing.", ADMIN_CATEGORY_DEBUG_GAME)
	var/mob/operator = user.mob
	if(!operator)
		return
	var/obj/item/stack/material/processed_alloy/stock = operator.get_active_hand()
	if(istype(stock))
		open_treatment(operator)
	else
		var/list/nearby_stock /*: list(/obj/item/stack/material/processed_alloy) */ = nearby_choices(operator)
		if(!length(nearby_stock))
			to_chat(operator, span_warning("Hold alloy sheets in your active hand or stand near a stack."))
			return
		open_stock(operator, nearby_stock)

GLOBAL_LIST_INIT(material_debug_treatments, list( //: list(text = text)
	"Particle conditioned" = MATERIAL_FIELD_PARTICLE,
	"Emitter charged" = MATERIAL_FIELD_EMITTER,
	"Fusion stabilized" = MATERIAL_FIELD_FUSION,
	"Radiation hardened" = MATERIAL_FIELD_RADIATION_HARDENED,
	"Field-energy storage" = MATERIAL_FIELD_ENERGY_STORAGE,
	"Carbon coating" = MATERIAL_SURFACE_CARBON,
	"Metal slime coating" = MATERIAL_SURFACE_SLIME_METAL,
	"Cryogenic slime coating" = MATERIAL_SURFACE_SLIME_CRYO,
	"Thermal slime coating" = MATERIAL_SURFACE_SLIME_THERMAL,
	"Conductive slime coating" = MATERIAL_SURFACE_SLIME_CONDUCTIVE,
	"Corrosion-resistant slime coating" = MATERIAL_SURFACE_SLIME_CORROSION,
	"Catalytic slime coating" = MATERIAL_SURFACE_SLIME_CATALYTIC,
	"Bluespace slime coating" = MATERIAL_SURFACE_SLIME_BLUESPACE,
))

/datum/admin_verb/debug_apply_material_treatment/proc/nearby_choices(mob/operator) as /list /*returns: list(/obj/item/stack/material/processed_alloy)*/
	var/list/nearby_stock /*: list(/obj/item/stack/material/processed_alloy) */ = list()
	for(var/obj/item/stack/material/processed_alloy/candidate in exterior_seen(operator))
		nearby_stock += candidate
	return nearby_stock

/datum/admin_verb/debug_apply_material_treatment/proc/current_stock(mob/operator, atom/nearby, nearby_answered as num) as /atom
	var/obj/item/stack/material/processed_alloy/stock = operator.get_active_hand()
	if(istype(stock))
		return stock
	return nearby_answered ? nearby : null

/datum/admin_verb/debug_apply_material_treatment/proc/open_stock(mob/operator, list/nearby_stock, selected_treatment) as null
	open_request(src, /datum/prompt/choice/material_debug_stock, PROC_REF(stock_answered), answerer = operator, choices = nearby_stock, selected_treatment = selected_treatment)

/datum/admin_verb/debug_apply_material_treatment/proc/open_treatment(mob/operator, atom/nearby, nearby_answered = FALSE as num) as null
	open_request(src, /datum/prompt/choice/material_debug_treatment, PROC_REF(treatment_answered), answerer = operator, subject = nearby, nearby_answered = nearby_answered, choices = GLOB.material_debug_treatments)

/datum/prompt/choice/material_debug_stock
	value = null //: /obj/item/stack/material/processed_alloy|null
	rights = R_DEBUG
	timeout = 0
	recheck_on_open = TRUE
	title = "Material Treatment"
	question = "Choose nearby alloy sheets."
	var/selected_treatment //: text|null

/datum/prompt/choice/material_debug_stock/recheck_extra()
	if(QDELETED(answerer) || !answerer.client)
		return "gone"
	var/datum/admin_verb/debug_apply_material_treatment/helper = owner
	var/obj/item/stack/material/processed_alloy/held = answerer.get_active_hand()
	if(!istype(held) && !length(helper.nearby_choices(answerer)))
		return "nearby"
	var/obj/item/stack/material/processed_alloy/selected_stock = value
	if(!isnull(value) && !istype(held) && QDELETED(selected_stock))
		return "stock"
	if(!isnull(value) && !isnull(selected_treatment))
		var/obj/item/stack/material/processed_alloy/stock = helper.current_stock(answerer, value, TRUE)
		if(QDELETED(stock) || !answerer.Adjacent(stock))
			return "stock"

/datum/prompt/choice/material_debug_treatment
	rights = R_DEBUG
	timeout = 0
	recheck_on_open = TRUE
	title = "Material Treatment"
	question = "Choose a treatment to apply at full test strength."
	var/nearby_answered = FALSE as num

/datum/prompt/choice/material_debug_treatment/recheck_extra()
	if(QDELETED(answerer) || !answerer.client)
		return "gone"
	var/datum/admin_verb/debug_apply_material_treatment/helper = owner
	var/obj/item/stack/material/processed_alloy/held = answerer.get_active_hand()
	if(!istype(held) && !length(helper.nearby_choices(answerer)))
		return "nearby"
	if(!isnull(value) && (istype(held) || nearby_answered))
		var/obj/item/stack/material/processed_alloy/stock = helper.current_stock(answerer, subject, nearby_answered)
		if(!value || QDELETED(stock) || !answerer.Adjacent(stock))
			return "stock"

/datum/admin_verb/debug_apply_material_treatment/proc/stock_answered(datum/act/request/context) as null
	var/datum/prompt/choice/material_debug_stock/request = context.request
	if(!context.answer)
		if(!isnull(request.value) && request.last_error == "nearby")
			to_chat(request.answerer, span_warning("Hold alloy sheets in your active hand or stand near a stack."))
		return
	if(isnull(request.selected_treatment))
		open_treatment(request.answerer, request.value, TRUE)
	else
		var/obj/item/stack/material/processed_alloy/stock = current_stock(request.answerer, request.value, TRUE)
		apply_treatment(request.answerer, stock, request.selected_treatment)

/datum/admin_verb/debug_apply_material_treatment/proc/treatment_answered(datum/act/request/context) as null
	var/datum/prompt/choice/material_debug_treatment/request = context.request
	if(!context.answer)
		if(!isnull(request.value) && request.last_error == "nearby")
			to_chat(request.answerer, span_warning("Hold alloy sheets in your active hand or stand near a stack."))
		return
	var/obj/item/stack/material/processed_alloy/held = request.answerer.get_active_hand()
	if(!istype(held) && !request.nearby_answered)
		open_stock(request.answerer, nearby_choices(request.answerer), request.value)
	else
		var/obj/item/stack/material/processed_alloy/stock = current_stock(request.answerer, request.subject, request.nearby_answered)
		apply_treatment(request.answerer, stock, request.value)

/datum/admin_verb/debug_apply_material_treatment/proc/apply_treatment(mob/operator, obj/item/stack/material/processed_alloy/stock, selection as text) as null
	var/datum/material_batch/batch = stock.physical_batch()?.copy_batch()
	if(!batch)
		return
	var/treatment = GLOB.material_debug_treatments[selection]
	if(findtext(treatment, "lattice") || (treatment in list(MATERIAL_FIELD_RADIATION_HARDENED, MATERIAL_FIELD_ENERGY_STORAGE)))
		batch.add_field_treatment(treatment, 100)
	else
		batch.add_surface_layer(treatment, 100, "debug treatment", 0)
	var/obj/item/stack/material/processed_alloy/replacement = replace_processed_stack(stock, batch, operator.drop_location())
	replaced_by(batch, replacement)
	if(replacement)
		operator.put_in_hands(replacement)
		to_chat(operator, span_notice("Applied [lowertext(selection)] to [replacement]."))

/// the output_stock this refers to (a relation view: null once it is deleted).
/obj/machinery/material_furnace/proc/output_stock() as /obj/item/stack/material/processed_alloy
	return output_stock

/// the stock this refers to (a relation view: null once it is deleted).
/obj/structure/material_anvil/proc/stock() as /obj/item/stack/material/processed_alloy
	return stock

/// Reference masses in kg/mol for aerosol feedstock. The existing chemistry
/// structure controls affinity for water. Ratios are integer parts so e.g.
/// 10:5 and 2:1 produce exactly the same substance regardless of pour order.
GLOBAL_LIST_INIT(mist_ingredient_masses, list( //: list(text = num)
		REAGENT_ID_WATER = 0.018, REAGENT_ID_CLEANER = 0.074, REAGENT_ID_LUMINOL = 0.177,
		REAGENT_ID_COOLANT = 0.062, REAGENT_ID_GLYCEROL = 0.092, REAGENT_ID_SUGAR = 0.180,
		REAGENT_ID_SODIUMCHLORIDE = 0.058, REAGENT_ID_SILICATE = 0.122,
		REAGENT_ID_CARBON = 0.012, REAGENT_ID_SILICON = 0.028, REAGENT_ID_IRON = 0.056,
		REAGENT_ID_COPPER = 0.064, REAGENT_ID_DRYAGENT = 0.111))

/// Only the furnace's own canonical formulas can generate reagent effects.
/// Other registered substances can have their own opaque discovery metadata.
/proc/mist_formula(key as text, list/recipe) as /list /*returns: list(text = num)*/
	var/list/formula = recipe?["formula"]
	if(!islist(formula) || length(formula) < 2 || length(formula) > 4 || !isnum(recipe["dewpoint"]) || recipe["dewpoint"] <= 0 || recipe["dewpoint"] > T0C + 50)
		return null
	var/list/masses /*: list(text = num) */ = GLOB.mist_ingredient_masses
	var/list/ids /*: list(text) */ = list()
	var/divisor = 0
	var/units = 0
	for(var/id in formula)
		if(!istext(id) || !masses[id])
			return null
		var/part = formula[id]
		if(!isnum(part) || part < 1 || part != round(part))
			return null
		units += part
		if(units > 120)
			return null
		ids += id
		divisor = chem_gcd(divisor, part)
	if(divisor != 1)
		return null
	var/list/pieces /*: list(text) */ = list()
	for(var/id in sortList(ids))
		pieces += "[id]:[formula[id]]"
	if(key != "mist.[jointext(pieces, ".")]")
		return null
	return formula

/obj/machinery/material_furnace/proc/valid_mist_ingredients() as num
	var/list/masses /*: list(text = num) */ = GLOB.mist_ingredient_masses
	if(!reagents || length(reagents.reagent_list) < 2 || length(reagents.reagent_list) > 4)
		return FALSE
	for(var/datum/reagent/R in reagents.reagent_list)
		if(!masses[R.id] || R.volume < 1 || R.volume != round(R.volume))
			return FALSE
	return TRUE

/obj/machinery/material_furnace/proc/mist_charge() as /list /*returns: list(text = list(text = num)|num|text)*/
	var/list/masses /*: list(text = num) */ = GLOB.mist_ingredient_masses
	if(!valid_mist_ingredients())
		return null
	var/list/ingredients /*: list(text) */ = list()
	var/divisor = 0
	for(var/datum/reagent/R in reagents.reagent_list)
		ingredients += R.id
		divisor = chem_gcd(divisor, R.volume)
	var/list/parts /*: list(text = num) */ = list()
	var/list/labels /*: list(text) */ = list()
	var/list/pieces /*: list(text) */ = list()
	var/total = 0
	var/mass = 0
	var/heat = 0
	var/polar = 0
	for(var/id in sortList(ingredients))
		var/datum/reagent/R = reagents.get_reagent(id)
		var/n = R.volume / divisor
		parts[id] = n
		pieces += "[id]:[n]"
		labels += "[n] [R.name]"
		total += n
		heat += R.specific_heat * n
		mass += masses[id] * n
		var/datum/chem_structure/structure = chem_structure_of(id)
		if(structure && (CHEM_TAG_POLAR in structure.tags))
			polar += n
	// More water-loving structures settle sooner. A coolant fraction
	// keeps a mixture airborne in warmer rooms for delivery by pipe.
	var/dew = T0C + 10 + 40 * polar / total - 50 * (parts[REAGENT_ID_COOLANT] || 0) / total
	var/glow = min(3, ceil(6 * (parts[REAGENT_ID_LUMINOL] || 0) / total))
	return list("key" = "mist.[jointext(pieces, ".")]", "name" = "Mist ([jointext(labels, ", ")])",
		"mass" = mass / total, "heat" = heat / (total * CHEM_GAS_MOLES_PER_UNIT), "glow" = glow,
		"formula" = parts, "dewpoint" = dew)

/obj/machinery/material_furnace/proc/mist_refusal(datum/act/op/A) as text
	if(firing || output_stock() || !operable() || !chamber_air)
		return "the furnace must be powered, idle and clear of finished stock"
	if(!valid_mist_ingredients())
		return "use two to four whole-unit ingredients: water, cleaner, luminol, coolant, glycerol, sugar, salt, silicate, carbon, silicon, iron, copper or drying agent"
	return null

/obj/machinery/material_furnace/proc/synthesize_mist(datum/act/op/A) as num
	var/list/charge = mist_charge()
	var/key = charge["key"]
	var/discovery = isnull(GAS_IDX(key))
	var/units = reagents.total_volume
	var/needed = 100 * units
	var/supplied = use_power_oneoff(needed)
	if(supplied < needed)
		if(supplied > 0)
			heat_add(chamber_air, supplied, HEAT_SOURCE_DEVICE)
		to_chat(A.actor, span_warning("The atomizer lost power. The medium was retained."))
		return OP_OK
	var/list/recipe = list("formula" = charge["formula"], "dewpoint" = charge["dewpoint"])
	if(isnull(register_gas_substance(key, charge["name"], charge["heat"], charge["mass"], XGM_GAS_CONTAMINANT | XGM_GAS_AEROSOL, /datum/gas/water_vapor, recipe, charge["glow"])))
		to_chat(A.actor, span_warning("The formula could not be registered. The medium was retained."))
		return OP_OK
	if(discovery)
		SSair.refresh_matter_recipes()
	var/datum/gas_mixture/cloud = new
	var/moles = units * CHEM_GAS_MOLES_PER_UNIT
	cloud.set_moles(key, moles)
	heat_set(cloud, max(TCMB, reagents.content_temperature()))
	heat_add(cloud, supplied, HEAT_SOURCE_DEVICE)
	if(cloud.transfer_to(chamber_air, moles))
		reagents.clear_reagents()
		to_chat(A.actor, span_notice("[discovery ? "Discovered" : "Reproduced"] [charge["name"]]. [round(moles, 0.01)] mol in the chamber."))
		material_log("[REF(src)] synthesized [moles] mol [key] from [units]u")
	consumed(cloud, src)
	return OP_OK

/// A small dose is captured by the charge. Put it through the same
/// process_chemistry path as a direct pour to preserve trace and slag rules.
/obj/machinery/material_furnace/proc/capture_mist() as null
	var/list/gases = chamber_air.get_gases()
	for(var/key in gases)
		if(!istext(key))
			continue
		var/list/formula = airborne_formula(key)
		if(!formula)
			continue
		var/parts = 0
		for(var/id in formula)
			parts += formula[id]
		var/units = min(6, reagents.get_free_space(), gases[key] / CHEM_GAS_MOLES_PER_UNIT)
		if(units <= 0)
			break
		chamber_air.adjust_moles(key, -units * CHEM_GAS_MOLES_PER_UNIT)
		for(var/id in formula)
			reagents.add_reagent(id, units * formula[id] / parts, safety = TRUE)
		material_log("[REF(src)] captured [units]u from [key] into the charge")

/obj/machinery/material_furnace/proc/mist_catalogue_ready(datum/act/op/A) as text
	if(!length(mist_choices(A)))
		return "no discoveries yet. Pour water and cleaner in equal whole units and choose Synthesize mist"
	return null

/obj/machinery/material_furnace/proc/mist_choices(datum/act/op/A) as /list /*returns: list(text = text)*/
	var/list/options /*: list(text = text) */ = list()
	for(var/key in gas_discoveries())
		if(mist_formula(key, gas_recipe(key)))
			options[GLOB.gas_data.name[key]] = key
	return options

/obj/machinery/material_furnace/proc/review_mist(datum/act/op/A) as num
	var/list/options = mist_choices(A)
	var/key = options[A.step_value("formula")]
	var/list/definition = gas_definition(key)
	var/list/recipe = definition?["recipe"]
	if(!recipe)
		return OP_DECLINE
	to_chat(A.actor, span_notice("[definition["name"]]. Numbers are parts by volume. Use whole units in this ratio. Settles below [round(recipe["dewpoint"], 0.1)] K. [definition["luminosity"] ? "This mist emits light." : "This mist does not emit light."]"))
	return OP_OK
