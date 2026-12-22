/// Event-driven physical responses for manufactured material forms. There is
/// deliberately no capability/tag list and no activation menu: each response
/// follows from a numeric material coefficient, the product geometry, and a
/// real event such as impact, radiation, heat, surgery, or reagent contact.

/datum/material/proc/apply_material_responses(obj/item/item) as null
	if(!item)
		return
	var/profile = material_build_view(item).profile
	var/electrical_form = istype(item, /obj/item/cell)
	var/medical_form = profile == MATERIAL_APPLICATION_SURGICAL || istype(item, /obj/item/surgical)
	var/armor_form = profile == MATERIAL_APPLICATION_ARMOR || istype(item, /obj/item/clothing) || istype(item, /obj/item/material/armor_plating)
	var/tool_form = profile == MATERIAL_APPLICATION_TOOL || istype(item, /obj/item/material)
	var/needs_response = \
		(electrical_form && (trait(MT_THERMOELECTRIC) || trait(MT_PIEZOELECTRIC) || trait(MT_FIELD_STORAGE) || trait(MT_RADIOVOLTAIC) || trait(MT_SUPERCONDUCTING))) || \
		(medical_form && (trait(MT_ANTIMICROBIAL) || trait(MT_HEMOSTATIC) || trait(MT_SORBENT) || trait(MT_TOXIC))) || \
		(armor_form && (trait(MT_REACTIVE) || trait(MT_SHAPE_MEMORY) || phase_change_capacity())) || \
		(tool_form && (trait(MT_SHAPE_MEMORY) || trait(MT_PIEZOELECTRIC) || trait(MT_SORBENT)))
	var/datum/material_response/existing = material_build_view(item).response
	if(existing)
		// Reconfiguration changes the source material without replacing the
		// response state and refilling its stored energy reservoirs.
		existing.material_id = name
		existing.electrical_form = electrical_form
		existing.medical_form = medical_form
		existing.armor_form = armor_form
		existing.tool_form = tool_form
		existing.stored_reactive_energy = min(existing.stored_reactive_energy, reactive_energy_capacity())
		registry_leave(REGISTRY_RADIOVOLTAIC_ITEMS, item)
		if(electrical_form && trait(MT_RADIOVOLTAIC))
			registry_join(REGISTRY_RADIOVOLTAIC_ITEMS, item)
	else if(needs_response)
		new /datum/material_response(item, src, electrical_form, medical_form, armor_form, tool_form)

/// The physical-response state of an item made of an engineered material (was the
/// material_response component). Owned by the item's build record (material_build_view(item).response);
/// observes its events with observe(). It pins its holder materialised (material_state.dm, state_refusal()).

/datum/material_response
	/// The item this state belongs to.
	var/obj/item/parent
	var/material_id as text|null
	var/electrical_form = FALSE as num
	var/medical_form = FALSE as num
	var/armor_form = FALSE as num
	var/tool_form = FALSE as num
	var/last_energy_settlement = 0 as num
	var/reference_temperature //: num
	var/next_piezo_response = 0 as num
	var/stored_phase_energy = 0 as num
	var/stored_reactive_energy = 0 as num

CAPABILITIES(/datum/material_response)
	ref_one(nameof(parent), /obj/item)

REGISTRY_MEMBERSHIP(/obj/item, REGISTRY_RADIOVOLTAIC_ITEMS)


/datum/material_response/New(obj/item/new_parent, datum/material/material, _electrical_form as num, _medical_form as num, _armor_form as num, _tool_form as num)
	. = ..()
	if(!isitem(new_parent) || !istype(material) || material_build_view(new_parent).response)
		log_runtime("material_response: cannot attach to [new_parent] ([material]); discarded")
		spent(src)
		return
	rel_set(src, nameof(parent), new_parent)
	var/datum/material_build/build = material_build(new_parent)
	rel_set(build, nameof(build.response), src)
	material_id = material.name
	electrical_form = !!_electrical_form
	medical_form = !!_medical_form
	armor_form = !!_armor_form
	tool_form = !!_tool_form
	STAMP(src, last_energy_settlement, CLOCK_WORLD)
	reference_temperature = ambient_temperature()
	stored_reactive_energy = armor_form ? material.reactive_energy_capacity() : 0
	if(material.sorbed_volume() > 0 && (medical_form || tool_form))
		var/obj/item/item = parent
		item.create_reagents(material.sorbed_volume())
	if(electrical_form && material.trait(MT_RADIOVOLTAIC) > 0)
		registry_join(REGISTRY_RADIOVOLTAIC_ITEMS, parent)
	observe(parent, /datum/notice/examine, src, then(PROC_REF(on_examine)))
	observe(parent, /datum/notice/atom_take_damage, src, then(PROC_REF(on_take_damage)))
	observe(parent, /datum/act/emp, src, adjusts_with(PROC_REF(on_pre_emp)))
	observe(parent, /datum/notice/atom_fire_act, src, then(PROC_REF(on_fire)))
	observe(parent, /datum/notice/atom_propagate_rad_pulse, src, then(PROC_REF(on_propagated_radiation)))
	observe(parent, /datum/notice/in_range_of_irradiation, src, then(PROC_REF(on_radiation)))
	observe(parent, /datum/notice/attacked_by, src, then(PROC_REF(on_attackby)))
	observe(parent, /datum/notice/material_surgery, src, then(PROC_REF(on_surgery)))

// its owner leaves the radiovoltaic registry (hooks and the `parent` back link
// clear with the links).
/datum/material_response/lifecycle_dematerialize()
	if(parent)
		registry_leave(REGISTRY_RADIOVOLTAIC_ITEMS, parent)
	..()

/datum/material_response/proc/material() as /datum/material
	return get_material_by_name(material_id)

/datum/material_response/proc/ambient_temperature() as num
	var/datum/material_service/service = material_service_of(parent)
	if(service)
		return service.temperature()
	var/turf/turf = get_turf(parent)
	var/datum/gas_mixture/air = turf?.return_air()
	return air ? air.return_temperature() : T20C

/datum/material_response/proc/settle_cell_energy() as num
	var/obj/item/cell/cell = parent
	var/datum/material/material = material()
	if(!electrical_form || !istype(cell) || !material)
		return 0
	var/now = world.time
	var/elapsed_seconds = min(max(now - last_energy_settlement, 0), 5 MINUTES) / 10
	var/current_temperature = ambient_temperature()
	var/generated = material.trait(MT_FIELD_STORAGE) / 2 * elapsed_seconds
	// Thermoelectric conversion is applied to real transferred heat by the
	// assembly thermal service, never to a difference between UI observations.
	reference_temperature = current_temperature
	last_energy_settlement = now
	return generated > 0 ? cell.give(min(generated, cell.amount_missing())) : 0

/datum/material_response/proc/on_examine(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/examine/event = N
	var/list/examine_text /*: list(text) */ = event.texts
	// Examine is a read: no settle_cell_energy() here. Settling charges the cell (set_charge() publishes, a rigged cell explodes),
	// which nested a publish inside the examine delivery and made looking at a cell bank energy. Use settles it (material_cell_use_cost()).
	var/datum/material/material = material()
	if(!material)
		return
	var/list/responses /*: list(text) */ = material.material_response_summary()
	if(length(responses))
		examine_text += span_notice("Physical responses: [jointext(responses, "; ")].")
	if(material.reactive_energy_capacity() > 0 && armor_form)
		examine_text += span_notice("Reactive layer energy: [round(stored_reactive_energy)]/[round(material.reactive_energy_capacity())] J.")
	if(material.phase_change_capacity() > 0 && armor_form)
		examine_text += span_notice("Thermal buffer: [round(stored_phase_energy)]/[round(material.phase_change_capacity())] J.")

/datum/material_response/proc/on_take_damage(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/material/material = material()
	if(!material)
		return
	if(material.trait(MT_SHAPE_MEMORY) > 0 && ambient_temperature() >= MATERIAL_SHAPE_MEMORY_TEMPERATURE)
		var/obj/item/item = parent
		after(item, 1 SECOND, TYPE_PROC_REF(/atom, repair_damage), with = list(max(1, round(material.trait(MT_SHAPE_MEMORY) / 20))))

/datum/material_response/proc/on_pre_emp(datum/act/emp/pulse) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/material/material = material()
	if(electrical_form && material?.critical_temperature() > 0 && ambient_temperature() < material.critical_temperature())
		pulse.protection |= EMP_PROTECT_SELF

/datum/material_response/proc/on_fire(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/material/material = material()
	if(!material || !armor_form || material.phase_change_capacity() <= 0)
		return
	var/turf/turf = get_turf(parent)
	var/datum/gas_mixture/air = turf?.return_air()
	if(!air)
		return
	var/remaining = material.phase_change_capacity() - stored_phase_energy
	if(remaining > 0 && air.return_temperature() > material.phase_change_temperature())
		var/available = max(0, -air.get_thermal_energy_change(material.phase_change_temperature()))
		var/absorbed = min(remaining, available)
		heat_add(air, -absorbed, HEAT_SOURCE_MATERIAL)
		stored_phase_energy += absorbed

/datum/material_response/proc/on_propagated_radiation(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	apply_radiation_energy(25)

/datum/material_response/proc/on_radiation(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/in_range_of_irradiation/event = N
	var/datum/radiation_pulse_information/pulse_information = event.pulse_information
	apply_radiation_energy(pulse_information?.strength || 1)

/datum/material_response/proc/apply_radiation_energy(strength as num) as null
	var/datum/material/material = material()
	if(!material || !electrical_form)
		return
	var/obj/item/cell/cell = parent
	var/radiovoltaic = material.trait(MT_RADIOVOLTAIC) / 100
	if(radiovoltaic > 0 && istype(cell))
		cell.give(max(1, round(radiovoltaic * max(strength, 1))))
	if(radiovoltaic > 0)
		var/obj/item/item = parent
		set_glow(item, GLOW(clamp(radiovoltaic * 5, 0.5, 5), clamp(radiovoltaic * 3, 0.3, 3), "#88ddff"))
		if(after_pending(src, "scintillation_timer"))
			cancel_after(src, "scintillation_timer")
		after(src, 5 SECONDS, PROC_REF(end_scintillation), key = "scintillation_timer")

/datum/material_response/proc/end_scintillation() as null
	var/obj/item/item = parent
	var/datum/material/material = material()
	if(!istype(item) || !material)
		return
	var/base_light = material_luminescence(material)
	if(base_light > 0)
		set_glow(item, GLOW(clamp(base_light / 20, 0.5, 4), clamp(base_light / 30, 0.3, 2), material.icon_colour))
	else
		set_glow(item, GLOW(0, null, null))

/datum/material_response/proc/on_attackby(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/attacked_by/event = N
	var/obj/item/weapon = event.item
	var/mob/living/user = event.user
	var/datum/material/material = material()
	if(!material)
		return
	if(armor_form && material.reactive_energy_capacity() > 0 && stored_reactive_energy < material.reactive_energy_capacity() && istype(weapon, /obj/item/cell))
		var/obj/item/cell/cell = weapon
		var/needed = material.reactive_energy_capacity() - stored_reactive_energy
		var/taken = min(needed, cell.charge)
		if(taken > 0)
			cell.use(taken)
			stored_reactive_energy += taken
			to_chat(user, span_notice("You discharge [round(taken)] units from [cell] into [parent]'s reactive layer."))
		return
	if(material.sorbed_volume() <= 0 || !(medical_form || tool_form) || !weapon?.reagents?.total_volume)
		return
	var/obj/item/item = parent
	var/transferred = weapon.reagents.trans_to(item, min(5, weapon.reagents.total_volume))
	if(transferred)
		to_chat(user, span_notice("[parent]'s open pores absorb [transferred] units from [weapon]."))

/datum/material_response/proc/respond_to_impact(atom/cause) as null
	var/datum/material/material = material()
	var/obj/item/item = parent
	if(!material || !istype(item))
		return
	if(electrical_form && material.trait(MT_PIEZOELECTRIC) > 0 && COOLDOWN_FINISHED(src, next_piezo_response))
		var/obj/item/cell/cell = istype(item, /obj/item/cell) ? item : item.get_cell()
		var/impact_force = max(combat_of(item).force, thrown_of(item).force)
		if(cell && impact_force > 0)
			COOLDOWN_START(src, next_piezo_response, 1 SECOND)
			cell.give(max(1, round(material.trait(MT_PIEZOELECTRIC) / 100 * impact_force)))
	if(material.sorbed_volume() > 0 && item.reagents?.total_volume && isliving(cause))
		item.reagents.trans_to(cause, min(2, item.reagents.total_volume))

/datum/material_response/proc/on_surgery(datum/notice/material_surgery/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/mob/living/carbon/human/target = A.patient
	var/target_zone = A.zone
	var/successful = A.success
	if(!successful || !medical_form || !istype(target))
		return
	var/datum/material/material = material()
	var/obj/item/organ/external/affected = target.get_organ(target_zone)
	if(!material || !affected)
		return
	var/antimicrobial = material.trait(MT_ANTIMICROBIAL)
	if(antimicrobial > 0)
		affected.germ_level = max(0, affected.germ_level - antimicrobial * 2)
		target.adjust_germ_level(-antimicrobial)
	var/hemostatic = material.trait(MT_HEMOSTATIC)
	if(hemostatic >= 50)
		affected.organ_clamp()
		for(var/datum/affliction/wound/internal_bleeding/wound in affected.get_wounds())
			wound.clamped = TRUE
	if(hemostatic > 0 && affected.get_trauma() + affected.get_burn() > 0)
		target.mend(TREAT_TISSUE_REPAIR, max(1, round(hemostatic / 20)), target_zone)
	// A tool with lead in it poisons the wound it works: the trace table's lead (or any toxic stock) shows here.
	var/toxic = material.trait(MT_TOXIC)
	if(toxic > 0)
		target.injure(INJURY_TOXIN, toxic * 0.05, null, parent, 0, null, INJURE_SILENT)
		material_log("[REF(parent)] ([material.name]) poisoned [key_name(target)] during surgery for [round(toxic * 0.05, 0.01)] toxin")

/datum/material_response/proc/absorb_reactive_hit(damage as num) as num
	if(!armor_form || damage <= 0 || stored_reactive_energy <= 0)
		return FALSE
	var/energy_cost = damage * 50
	if(stored_reactive_energy < energy_cost)
		return FALSE
	stored_reactive_energy -= energy_cost
	new /obj/effect/effect/sparks(get_turf(parent))
	return TRUE

/// What each trait the material has does, in words (examine, the picker and the engineering window).
/datum/material/proc/material_response_summary() as /list /*returns: list(text)*/
	var/list/result /*: list(text) */ = list()
	if(trait(MT_SUPERCONDUCTING) > 0) result += "superconducts below [round(critical_temperature())] K"
	if(phase_change_capacity() > 0) result += "buffers [round(phase_change_capacity())] J near [round(phase_change_temperature())] K"
	if(trait(MT_THERMOELECTRIC) > 0) result += "thermoelectric [round(trait(MT_THERMOELECTRIC) / 100, 0.01)]"
	if(trait(MT_PIEZOELECTRIC) > 0) result += "piezoelectric [round(trait(MT_PIEZOELECTRIC) / 100, 0.01)]"
	if(trait(MT_RADIOVOLTAIC) > 0) result += "radiovoltaic [round(trait(MT_RADIOVOLTAIC) / 100, 0.01)]"
	if(trait(MT_FIELD_STORAGE) > 0) result += "stores [round(trait(MT_FIELD_STORAGE) * 1000)] units of deposited field energy and gives back [round(trait(MT_FIELD_STORAGE) / 2, 0.1)] charge/s"
	if(trait(MT_EXOTHERMIC) > 0) result += "releases [round(trait(MT_EXOTHERMIC) * 5)] J/s as heat"
	if(trait(MT_THERMAL_SWITCH) > 0) result += "opens a thermal path above [round(thermal_switch_temperature())] K"
	if(trait(MT_SHAPE_MEMORY) > 0) result += "recovers above [round(MATERIAL_SHAPE_MEMORY_TEMPERATURE)] K"
	if(trait(MT_REACTIVE) > 0) result += "stores [round(reactive_energy_capacity())] J reactive energy"
	if(trait(MT_CATALYTIC) > 0) result += "catalytic surface [round(trait(MT_CATALYTIC))]"
	if(trait(MT_ANTIMICROBIAL) > 0) result += "antimicrobial [round(trait(MT_ANTIMICROBIAL))]"
	if(trait(MT_HEMOSTATIC) > 0) result += "hemostatic [round(trait(MT_HEMOSTATIC))]"
	if(trait(MT_SORBENT) > 0) result += "sorbs [round(sorbed_gas(), 0.1)] mol gas and holds [round(sorbed_volume(), 0.1)]u reagent"
	if(trait(MT_LUMINESCENT) > 0) result += "glows [round(trait(MT_LUMINESCENT))]"
	if(trait(MT_RADIOACTIVE) > 0) result += "radioactive [round(trait(MT_RADIOACTIVE))]"
	if(trait(MT_TOXIC) > 0) result += "toxic [round(trait(MT_TOXIC))]"
	return result

/obj/item/proc/material_response_impact(turf/where, atom/cause) as null
	material_build_of(src)?.response?.respond_to_impact(cause)

/obj/item/proc/material_reactive_absorb(damage as num) as num
	return material_build_of(src)?.response?.absorb_reactive_hit(damage) || FALSE

/obj/item/proc/material_cell_use_cost(amount as num) as num
	material_build_of(src)?.response?.settle_cell_energy()
	// Superconductors eliminate conductor loss; they do not multiply stored
	// energy. Throughput and heat are handled by the cell's conductor role.
	return amount
