// Compatibility fields retained for save data and older callers (the engineered id and profile, the surgery and
// tool bonuses, effective density and resistance, the gun deltas) are the item's /datum/material_build
// (material_state.dm). New fabrication records every functional part in the object's material blueprint.

// A pristine item (its type's own template and total, every role at the template's default, nothing customised: what apply_blueprint_effects() builds
// on a fresh item) has the same materials as every other fresh item of its type, so they are resolved once per type (pristine_blueprint_build()) and
// read from that table; the effects written are the same.

/// Role -> its default material, role -> units, and the primary material of a pristine `item_type`, as a list ("materials", "amounts", "primary").
DECLARE_SHARED_CACHE(pristine_blueprint, GLOBAL_PROC_REF(pristine_blueprint_build), SC_NEVER) //: list(path = record(materials = list(text = /datum/material|null), amounts = list(text = num), primary = /datum/material|null))

/proc/pristine_blueprint_build(item_type /*: /obj/item */) as /list /*returns: list(text = json|path)*/
	var/obj/item/proto = item_type
	var/datum/material_template/template = material_template_singleton(initial(proto.material_template))
	var/list/materials /*: list(text = /datum/material|null) */ = list()
	for(var/role in template?.roles)
		var/material_id = template.default_material(role)
		materials[role] = material_id ? get_material_by_name(material_id) : null
	var/datum/material/primary = null
	for(var/role in GLOB.primary_construction_roles)
		if(materials[role])
			primary = materials[role]
			break
	return list("materials" = materials, "amounts" = template ? template.role_amounts(initial(proto.material_total)) : list(), "primary" = primary)

/// Whether this item is built as its type declares: its own template and total, no part changed and nothing customised.
/obj/item/proc/blueprint_pristine() as num
	if(material_template != initial(material_template) || material_total != initial(material_total) || material_template == /datum/material_template/mix)
		return FALSE
	return !length(material_build_of(src)?.overrides) && !material_assembly_view(src).custom

/// The material of `role`: from the type's table for a pristine item (`pristine`, CACHED(pristine_blueprint)), else resolved (material_for_role()).
/obj/item/proc/blueprint_material(list/pristine, role as text) as /datum/material
	if(pristine)
		var/list/materials = pristine["materials"]
		return materials[role]
	return material_for_role(role)

/// Type -> the worked effects of a pristine item of it (blueprint_worked_effects()).
GLOBAL_LIST_EMPTY(pristine_blueprint_effects) //: list(path = list(text = num))

/// What this item's blend of materials gives it: "total" (units of material counted), "density", "resistance" (the weighted dielectric strength),
/// "throw_speed", "throw_range", "siemens" and "max_integrity" (the numbers its handling, conduction and integrity are set to). A pure function of the
/// type's declarations, the item's template and total and the materials, so a pristine item's is kept per type.
/obj/item/proc/blueprint_worked_effects(list/pristine, datum/material/primary, application_profile as text) as /list /*returns: list(text = num)*/
	var/total_amount = 0
	var/weighted_density = 0
	var/weighted_dielectric = 0
	var/datum/material_template/template = get_material_template()
	var/list/amounts = pristine ? pristine["amounts"] : template?.role_amounts(get_material_total())
	for(var/role in amounts)
		var/datum/material/part_material = blueprint_material(pristine, role)
		var/part_amount = amounts[role]
		if(!part_material || part_amount <= 0)
			continue
		total_amount += part_amount
		weighted_density += part_material.weight * part_amount
		weighted_dielectric += part_material.dielectric_strength() * part_amount
	var/list/worked /*: list(text = num) */ = list("total" = total_amount)
	if(total_amount <= 0)
		return worked
	var/effective_density = weighted_density / total_amount
	var/effective_resistance = weighted_dielectric / total_amount
	worked["density"] = effective_density
	worked["resistance"] = effective_resistance
	// Density changes the physical handling of every manufactured object;
	// dielectric performance changes its real electrical coupling.
	worked["throw_speed"] = max(1, round(motion_of_type(type).throw_speed * clamp(100 / max(effective_density, 10), 0.5, 1.5)))
	worked["throw_range"] = max(1, round(motion_of_type(type).throw_range * clamp(100 / max(effective_density, 10), 0.5, 1.5)))
	worked["siemens"] = clamp(protection_of_type(type).siemens * (1.25 - effective_resistance / 125), 0.05, 2)
	if(max_integrity > 0)
		var/datum/material/structure = blueprint_material(pristine, MATERIAL_ROLE_STRUCTURE) || blueprint_material(pristine, MATERIAL_ROLE_FRAME) || blueprint_material(pristine, MATERIAL_ROLE_BODY) || primary
		var/datum/material_template/reference_template = material_template_for_application(application_profile)
		var/reference_id = MAT_STEEL
		for(var/role in list(MATERIAL_ROLE_STRUCTURE, MATERIAL_ROLE_FRAME, MATERIAL_ROLE_BODY))
			var/default_id = reference_template.default_material(role)
			if(default_id)
				reference_id = default_id
				break
		var/datum/material/reference = get_material_by_name(reference_id)
		var/integrity_factor = clamp(structure.toughness / max(reference.toughness, 1), 0.2, 4)
		worked["max_integrity"] = max(1, round(initial(max_integrity) * integrity_factor))
	return worked

/obj/item/proc/apply_material_role_effects(application_profile as text) as num
	BOOT_PHASE_BEGIN(bp_roles)
	// A fresh item of its type's own blueprint reads its materials from its type's table (resolved once); anything else resolves them one by one.
	var/list/pristine = blueprint_pristine() ? CACHED(pristine_blueprint, type) : null
	var/datum/material/primary = pristine ? pristine["primary"] : primary_construction_material()
	if(!primary)
		return FALSE
	var/datum/material_build/build = material_build(src)
	BOOT_PHASE_END(bp_roles, "blueprint effects: resolve materials and build record", src)
	BOOT_PHASE_BEGIN(bp_density)
	build.engineered_id = primary.name
	build.profile = application_profile
	// What a fresh item of a type works out (its blend of materials and what follows from it) is the same for every one of them: worked out by the first
	// and read from the type's row by the rest. A customised or re-blueprinted item works it out itself.
	var/list/worked = pristine ? GLOB.pristine_blueprint_effects[type] : null
	if(!worked)
		worked = blueprint_worked_effects(pristine, primary, application_profile)
		if(pristine)
			GLOB.pristine_blueprint_effects[type] = worked
	var/total_amount = worked["total"]
	if(total_amount > 0)
		build.effective_density = num_or_null(worked["density"])
		build.effective_electrical_resistance = num_or_null(worked["resistance"])
		set_throw_speed(worked["throw_speed"])
		set_throw_range(worked["throw_range"])
		set_siemens_coefficient(worked["siemens"])
		worn_protection_changed()
	BOOT_PHASE_END(bp_density, "blueprint effects: density and handling", src)
	BOOT_PHASE_BEGIN(bp_integrity)
	var/datum/material/structure = blueprint_material(pristine, MATERIAL_ROLE_STRUCTURE) || blueprint_material(pristine, MATERIAL_ROLE_FRAME) || blueprint_material(pristine, MATERIAL_ROLE_BODY) || primary
	if(max_integrity > 0 && total_amount > 0 && worked["max_integrity"])
		var/condition = atom_rules_of(src).uses_integrity ? get_integrity() / max_integrity : 1
		set_max_integrity(num_or_null(worked["max_integrity"]))
		if(atom_rules_of(src).uses_integrity)
			update_integrity(max_integrity * condition)
	BOOT_PHASE_END(bp_integrity, "blueprint effects: integrity", src)
	BOOT_PHASE_BEGIN(bp_behaviors)
	primary.apply_material_behaviors(src)
	BOOT_PHASE_END(bp_behaviors, "blueprint effects: material behaviors", src)
	BOOT_PHASE_BEGIN(bp_profile)
	// The standard everything is calibrated against: a part of steel gets the baseline its item was authored with.
	var/datum/material/steel = get_material_by_name(MAT_STEEL)
	switch(application_profile)
		if(MATERIAL_APPLICATION_TOOL)
			var/datum/material/working = blueprint_material(pristine, MATERIAL_ROLE_WORKING) || primary
			var/datum/material/grip = blueprint_material(pristine, MATERIAL_ROLE_GRIP) || primary
			set_force(max(combat_of_type(type).force, round((working.strength + working.weight) / 18)))
			set_throwforce(max(thrown_of_type(type).force, round((working.toughness * MATERIAL_HP_PER_TOUGHNESS + working.weight) / 28)))
			set_toolspeed(clamp(1.25 - (working.strength + (working.toughness - steel.toughness) + (grip.toughness - steel.toughness) * 0.25) / 245, 0.35, 1.25))
		if(MATERIAL_APPLICATION_SURGICAL)
			var/datum/material/working = blueprint_material(pristine, MATERIAL_ROLE_WORKING) || primary
			var/datum/material/grip = blueprint_material(pristine, MATERIAL_ROLE_GRIP) || primary
			set_force(max(combat_of_type(type).force, round(working.strength / 8)))
			set_toolspeed(clamp(1.15 - (working.strength + (working.toughness - steel.toughness) + (working.corrosion_resistance - steel.corrosion_resistance) + (grip.toughness - steel.toughness) * 0.4 + (grip.dielectric_strength() - steel.dielectric_strength()) * 0.2) / 390, 0.3, 1.15))
			build.surgery_cleanliness_bonus = clamp(round(((working.corrosion_resistance - steel.corrosion_resistance) * 1.5 + (working.heat_resistance - steel.heat_resistance)) / 3), 0, 35)
			build.tool_quality_bonus = clamp(round((working.strength + (working.toughness - steel.toughness) + working.quality()) / 20), 0, 15)
		if(MATERIAL_APPLICATION_CELL)
			if(istype(src, /obj/item/cell))
				var/obj/item/cell/cell = src
				var/datum/material/electrode = blueprint_material(pristine, MATERIAL_ROLE_ELECTRODE) || primary
				var/datum/material/conductor = blueprint_material(pristine, MATERIAL_ROLE_CONDUCTOR) || primary
				var/datum/material/insulation = blueprint_material(pristine, MATERIAL_ROLE_INSULATION)
				var/datum/material/thermal = blueprint_material(pristine, MATERIAL_ROLE_THERMAL) || conductor
				var/datum/material/casing = blueprint_material(pristine, MATERIAL_ROLE_STRUCTURE) || primary
				var/datum/material/reference_electrode = get_material_by_name(MAT_COPPER)
				var/reference_capacity = 0.65 + reference_electrode.conductivity / 140 + reference_electrode.heat_resistance / 350
				var/capacity_factor = clamp((0.65 + electrode.conductivity / 140 + electrode.heat_resistance / 350) / reference_capacity, 0.5, 2)
				cell.set_maxcharge(round(initial(cell.maxcharge) * capacity_factor))
				// Beam-conditioned crystalline electrodes retain deposited field
				// energy as real cell capacity rather than an abstract quality bonus.
				cell.set_maxcharge(cell.maxcharge + round(electrode.trait(MT_FIELD_STORAGE) * 1000))
				cell.set_charge(min(cell.charge, cell.maxcharge))
				cell.material_emp_resistance = clamp(round((insulation?.dielectric_strength() || 0) * 0.5 + conductor.conductivity * 0.1 + casing.heat_resistance * 0.2), 0, 90)
				cell.robot_durability = clamp(round(casing.toughness), 20, 125)
				cell.set_material_discharge_limit(max(1, round(initial(cell.maxcharge) * clamp((conductor.conductivity + thermal.heat_resistance * 0.5 + thermal.conductivity * 0.5) / 150, 0.1, 2))))
		if(MATERIAL_APPLICATION_ARMOR)
			if(istype(src, /obj/item/clothing))
				var/obj/item/clothing/clothing = src
				clothing.set_material(structure.name)
				// The outer layer remains the exposed material for reactions and appearance;
				// the load-bearing layer supplies the actual armor calculation.
				set_color(blueprint_material(pristine, MATERIAL_ROLE_JACKET)?.icon_colour || structure.icon_colour)
				var/datum/material/liner = blueprint_material(pristine, MATERIAL_ROLE_LINER) || structure
				clothing.set_siemens_coefficient(clamp(protection_of_type(clothing.type).siemens * (1.2 - liner.dielectric_strength() / 125), 0.05, 2))
				clothing.set_permeability_coefficient(clamp(protection_of_type(clothing.type).permeability * (1.2 - (liner.corrosion_resistance - steel.corrosion_resistance) / 125), 0.05, 2))
				clothing.worn_protection_changed()
		if(MATERIAL_APPLICATION_MACHINE_PART, MATERIAL_APPLICATION_CAPACITOR, MATERIAL_APPLICATION_MANIPULATOR, MATERIAL_APPLICATION_MATTER_BIN, MATERIAL_APPLICATION_SCANNER, MATERIAL_APPLICATION_LASER)
			if(istype(src, /obj/item/stock_parts))
				var/obj/item/stock_parts/part = src
				part.set_material_id(primary.name)
				part.rating = part.get_rating()
		if(MATERIAL_APPLICATION_FIREARM)
			if(istype(src, /obj/item/gun))
				var/obj/item/gun/gun = src
				var/datum/material/barrel = blueprint_material(pristine, MATERIAL_ROLE_BARREL) || primary
				var/datum/material/receiver = blueprint_material(pristine, MATERIAL_ROLE_STRUCTURE) || primary
				var/datum/material/grip = blueprint_material(pristine, MATERIAL_ROLE_GRIP) || receiver
				gun.accuracy -= build.accuracy_delta
				gun.recoil -= build.recoil_delta
				build.accuracy_delta = clamp(round((barrel.strength + (barrel.heat_resistance - steel.heat_resistance) + barrel.fracture_toughness() - barrel.brittleness()) / 35) - 4, -8, 8)
				build.recoil_delta = clamp(round((receiver.brittleness() - receiver.fracture_toughness() - (grip.toughness - steel.toughness) * 0.5) / 35), -3, 3)
				gun.accuracy += build.accuracy_delta
				gun.recoil = max(0, gun.recoil + build.recoil_delta)
		if(MATERIAL_APPLICATION_PROJECTILE)
			var/datum/material/projectile_material = blueprint_material(pristine, MATERIAL_ROLE_WORKING) || primary
			if(istype(src, /obj/item/ammo_magazine))
				var/obj/item/ammo_magazine/magazine = src
				magazine.set_forged_materials(projectile_material, blueprint_material(pristine, MATERIAL_ROLE_JACKET), blueprint_material(pristine, MATERIAL_ROLE_CASING), blueprint_material(pristine, MATERIAL_ROLE_PRIMER))
			else if(istype(src, /obj/item/ammo_casing))
				var/obj/item/ammo_casing/casing = src
				casing.set_forged_materials(projectile_material, blueprint_material(pristine, MATERIAL_ROLE_JACKET), blueprint_material(pristine, MATERIAL_ROLE_CASING), blueprint_material(pristine, MATERIAL_ROLE_PRIMER))
		if(MATERIAL_APPLICATION_MAGAZINE)
			if(istype(src, /obj/item/ammo_magazine))
				var/obj/item/ammo_magazine/magazine = src
				var/datum/material/projectile_material = blueprint_material(pristine, MATERIAL_ROLE_WORKING) || primary
				magazine.set_forged_materials(projectile_material, blueprint_material(pristine, MATERIAL_ROLE_JACKET), blueprint_material(pristine, MATERIAL_ROLE_CASING), blueprint_material(pristine, MATERIAL_ROLE_PRIMER))
		if(MATERIAL_APPLICATION_ENERGY_DEVICE)
			if(istype(src, /obj/item/gun))
				var/obj/item/gun/gun = src
				var/datum/material/emitter = blueprint_material(pristine, MATERIAL_ROLE_EMITTER) || primary
				var/datum/material/optics = blueprint_material(pristine, MATERIAL_ROLE_OPTICAL) || emitter
				gun.accuracy -= build.accuracy_delta
				build.accuracy_delta = clamp(round(((emitter.heat_resistance - steel.heat_resistance) + optics.quality() + optics.strength - optics.brittleness()) / 45) - 4, -8, 8)
				gun.accuracy += build.accuracy_delta
				if(istype(gun, /obj/item/gun/energy))
					var/obj/item/gun/energy/energy_gun = gun
					var/datum/material/conductor = blueprint_material(pristine, MATERIAL_ROLE_CONDUCTOR) || primary
					var/datum/material/thermal = blueprint_material(pristine, MATERIAL_ROLE_THERMAL) || conductor
					energy_gun.set_charge_cost(max(1, round(initial(energy_gun.charge_cost) * clamp(1.35 - conductor.conductivity / 200 - thermal.conductivity / 500, 0.55, 1.5))))
		if(MATERIAL_APPLICATION_SOFT_GOODS)
			if(istype(src, /obj/item/clothing))
				var/obj/item/clothing/clothing = src
				var/datum/material/fabric = blueprint_material(pristine, MATERIAL_ROLE_FABRIC) || primary
				clothing.set_material(fabric.name)
				set_color(fabric.icon_colour)
				var/datum/material/reinforcement = blueprint_material(pristine, MATERIAL_ROLE_STRUCTURE) || fabric
				clothing.set_permeability_coefficient(clamp(protection_of_type(clothing.type).permeability * (1.15 - (reinforcement.corrosion_resistance - steel.corrosion_resistance) / 150), 0.05, 2))
		if(MATERIAL_APPLICATION_CABLE)
			var/datum/material/conductor = blueprint_material(pristine, MATERIAL_ROLE_CONDUCTOR) || primary
			build.engineered_id = conductor.name
		if(MATERIAL_APPLICATION_LIGHT)
			if(istype(src, /obj/item/light))
				var/obj/item/light/light = src
				var/datum/material/emitter = blueprint_material(pristine, MATERIAL_ROLE_EMITTER) || primary
				var/datum/material/optics = blueprint_material(pristine, MATERIAL_ROLE_OPTICAL) || emitter
				var/datum/material/contacts = blueprint_material(pristine, MATERIAL_ROLE_CONTACTS) || primary
				// Glass emitter + glass optics + copper contacts are the ordinary
				// station-light baseline. Material selection modifies that authored
				// output; it must not replace it with an arbitrary absolute scale.
				var/output_factor = clamp((material_luminescence(emitter) * 2 + emitter.conductivity + contacts.conductivity) / 53, 0.35, 2)
				var/optical_factor = clamp((optics.quality() + optics.toughness * MATERIAL_HP_PER_TOUGHNESS) / 180, 0.5, 1.5)
				light.brightness_power = max(0.2, light.init_brightness_power * output_factor)
				light.brightness_range = max(1, round(light.init_brightness_range * optical_factor))
				light.nightshift_power = max(0.1, light.init_nightshift_power * output_factor)
				light.nightshift_range = max(1, round(light.init_nightshift_range * optical_factor))
	BOOT_PHASE_END(bp_profile, "blueprint effects: application profile", src)
	return TRUE

/obj/item/cell
	var/material_discharge_limit = INFINITY as num

/// How clean the material is, 0-100: an ordinary material 80, a processed alloy its batch's quality (100 minus its flaws).
/datum/material/proc/quality() as num
	if(istype(src, /datum/material/processed_alloy))
		var/datum/material/processed_alloy/processed = src
		return processed.batch_template ? 100 - processed.batch_template.flaws : 80
	return 80

/obj/item/get_material()
	var/datum/material/constructed = primary_construction_material()
	if(constructed)
		return constructed
	var/engineered_id = material_build_view(src).engineered_id
	if(engineered_id)
		return get_material_by_name(engineered_id)
	return ..()

/obj/item/examine(mob/user)
	. = ..()
	var/datum/material_build/build = material_build_view(src)
	if(build.engineered_id && !has_functional_construction())
		var/datum/material/material = get_material_by_name(build.engineered_id)
		if(material)
			. += span_notice("Engineered from <b>[material.display_name]</b> for [build.profile].")

/obj/machinery/portable_atmospherics/canister
	var/pressure_liner_material_id as text|null

/obj/machinery/portable_atmospherics/canister/examine(mob/user)
	. = ..()
	var/datum/material/liner = material_for_role(MATERIAL_ROLE_LINER)
	if(liner)
		. += span_notice("Pressure liner: <b>[liner.display_name]</b> ([round(material_liner_integrity)]% intact); shell rated to [round(effective_maximum_pressure() / ONE_ATMOSPHERE, 0.1)] atmospheres.")

/// Apply the declared blueprint's physical effects (integrity, handling, and family
/// stats such as a cell's discharge limit) to a freshly made item. Stores no lists.
/obj/item/proc/apply_blueprint_effects() as null
	var/datum/material_template/template = get_material_template()
	if(template && !template.bulk)
		apply_material_role_effects(template.application)
