/***************************************************************
** Design Datums   **
** All the data for building stuff.   **
***************************************************************/
/*
For the materials datum, it assumes you need reagents unless specified otherwise. To designate a material that isn't a reagent,
you use one of the material IDs below. These are NOT ids in the usual sense (they aren't defined in the object or part of a datum),
they are simply references used as part of a "has materials?" type proc. They all start with a $ to denote that they aren't reagents.
The currently supporting non-reagent materials. All material amounts are set as the define SHEET_MATERIAL_AMOUNT, which defaults to 100

Don't add new keyword/IDs if they are made from an existing one (such as rods which are made from iron). Only add raw materials.

Design Guidelines
- When adding new designs, check rdreadme.dm to see what kind of things have already been made and where new stuff is needed.
- A single sheet of anything is 100 units of material. Materials besides iron/glass require help from other jobs (mining for
other types of metals and chemistry for reagents).
- Add the AUTOLATHE tag to
*/

//DESIGNS ARE GLOBAL. DO NOT CREATE OR DESTROY THEM AT RUNTIME OUTSIDE OF INIT, JUST REFERENCE THEM TO WHATEVER YOU'RE DOING! //why are you yelling?
//DO NOT REFERENCE OUTSIDE OF SSRESEARCH. USE THE PROCS IN SSRESEARCH TO OBTAIN A REFERENCE.

/datum/design_techweb //Datum for object designs, used in construction
	/// Name of the created object
	var/name = "Name" as text
	/// Description of the created object
	var/desc = null as text|null
	/// The ID of the design. Used for quick reference. Alphanumeric, lower-case, no symbols
	var/id = DESIGN_ID_IGNORE as text
	/// Bitflags indicating what machines this design is compatable with. ([IMPRINTER]|[AWAY_IMPRINTER]|[PROTOLATHE]|[AWAY_LATHE]|[AUTOLATHE]|[MECHFAB]|[BIOGENERATOR]|[LIMBGROWER]|[SMELTER])
	var/build_type = null as num|null
	/// List of materials required to create one unit of the product. Format is (typepath or caregory) -> amount
	var/list/materials = list() /* ALLOW(instance_list): the design's material cost table: always filled with its materials, so a lazy list saves nothing */ //: list(text = num)
	/// Optional application bridge for ordinary items that do not implement set_material.
	var/material_application = null //: text|null
	/// Blueprint (a /datum/material_template path) for this design's configurable
	/// parts. When omitted, it comes from the product type's declared template or
	/// from the design's application profile.
	var/material_template //: path /datum/material_template
	/// Material units the blueprint splits between its parts.
	var/material_total = 0 as num
	/// Original canonical material costs retained for coverage tests, UI
	/// comparison, and exact standard-configuration accounting.
	var/list/standard_material_costs //: list(text = num)
	/// Total physical feedstock used by the original recipe. Family blueprints
	/// must conserve this even when they replace abstract ingredients.
	var/original_material_total = 0 as num
	/// The amount of time required to create one unit of the product.
	var/construction_time = 3.2 SECONDS as num
	/// The typepath of the object produced by this design
	var/build_path = null //: path|text|null
	/// Reagent produced by this design. Currently only supported by the biogenerator.
	var/make_reagent //: path|null
	/// What categories this design falls under. Used for sorting in production machines.
	var/list/category = list() /* ALLOW(instance_list): d: every design is in a category (singletons) */ //: list(text)
	/// List of reagents required to create one unit of the product. Currently only supported by the limb grower.
	var/list/reagents_list /* Lazy */ //: list(text = num)
	/// How many times faster than normal is this to build on the protolathe
	var/lathe_time_factor = 1 as num
	/// Bitflags indicating what departmental lathes should be allowed to process this design.
	var/departmental_flags = ALL as num
	/// What techwebs nodes unlock this design. Constructed by SSresearch
	var/list/unlocked_by /* Lazy list of node ids; built by SSresearch */ //: list(text)
	/// Override for the automatic icon generation used for the research console.
	var/research_icon //: /icon|null
	/// Override for the automatic icon state generation used for the research console.
	var/research_icon_state as text|null

/datum/design_techweb/error_design
	name = "ERROR"
	desc = "This usually means something in the database has corrupted. If this doesn't go away automatically, inform Central Command so their techs can fix this ASAP(tm)"

/datum/design_techweb/New()
	. = ..()

// Designs are immutable global datums registered at startup via SSresearch.
// Destroying one at runtime would corrupt every techweb that holds a reference to its ID,
// so qdel() refuses (the error_design base instance may still be deleted).
/datum/design_techweb/lifecycle_keep(force as num)
	if(id == DESIGN_ID_IGNORE)
		return FALSE
	stack_trace("Attempted to destroy techweb design '[id]' ([type]) at runtime; designs are immutable global datums")
	return TRUE

/datum/design_techweb/lifecycle_dematerialize()
	SSresearch.techweb_designs?.Remove(id)
	..()

/datum/design_techweb/proc/InitializeMaterials() as null
	var/list/temp_list = list()
	for(var/i in materials) //Go through all of our materials, get the subsystem instance, and then replace the list.
		var/amount = materials[i]
		if(!istext(i)) //Not a category, so get the ref the normal way
			var/datum/material/M = GET_MATERIAL_REF(i)
			temp_list[M] = amount
		else
			temp_list[i] = amount
	set_materials(temp_list)
	initialize_material_slots_from_costs()

/proc/material_application_for_product(build_path /*: path|text */, explicit_application = null as text) as text
	build_path = saved_type_path(build_path) // a design product may be a VARIANT() reference
	if(ispath(build_path, /obj/item/material/knife) || ispath(build_path, /obj/item/material/kitchen/utensil) || ispath(build_path, /obj/item/stock_parts/spring) || ispath(build_path, /obj/item/stock_parts/gear) || ispath(build_path, /obj/item/stock_parts/console_screen))
		return MATERIAL_APPLICATION_MONOLITHIC
	if(ispath(build_path, /obj/item/cell))
		return MATERIAL_APPLICATION_CELL
	if(ispath(build_path, /obj/item/stock_parts/capacitor))
		return MATERIAL_APPLICATION_CAPACITOR
	if(ispath(build_path, /obj/item/stock_parts/manipulator))
		return MATERIAL_APPLICATION_MANIPULATOR
	if(ispath(build_path, /obj/item/stock_parts/matter_bin))
		return MATERIAL_APPLICATION_MATTER_BIN
	if(ispath(build_path, /obj/item/stock_parts/scanning_module))
		return MATERIAL_APPLICATION_SCANNER
	if(ispath(build_path, /obj/item/stock_parts/micro_laser))
		return MATERIAL_APPLICATION_LASER
	if(ispath(build_path, /obj/item/stock_parts))
		return MATERIAL_APPLICATION_MECHANICAL
	if(ispath(build_path, /obj/item/circuitboard))
		return MATERIAL_APPLICATION_CIRCUIT_BOARD
	if(ispath(build_path, /obj/item/multitool))
		return MATERIAL_APPLICATION_ELECTRONICS
	if(ispath(build_path, /obj/item/analyzer) || ispath(build_path, /obj/item/healthanalyzer) || ispath(build_path, /obj/item/t_scanner) || ispath(build_path, /obj/item/gps) || ispath(build_path, /obj/item/radio) || ispath(build_path, /obj/item/pda) || ispath(build_path, /obj/item/reagent_scanner) || ispath(build_path, /obj/item/slime_scanner) || ispath(build_path, /obj/item/robotanalyzer) || ispath(build_path, /obj/item/motiontracker) || ispath(build_path, /obj/item/flashlight))
		return MATERIAL_APPLICATION_ELECTRONICS
	if(ispath(build_path, /obj/item/ammo_casing))
		return MATERIAL_APPLICATION_PROJECTILE
	if(ispath(build_path, /obj/item/ammo_magazine))
		return MATERIAL_APPLICATION_MAGAZINE
	if(ispath(build_path, /obj/item/gun/energy) || ispath(build_path, /obj/item/gun/magnetic))
		return MATERIAL_APPLICATION_ENERGY_DEVICE
	if(ispath(build_path, /obj/item/gun))
		return MATERIAL_APPLICATION_FIREARM
	if(ispath(build_path, /obj/item/surgical/bonegel))
		return null
	if(ispath(build_path, /obj/item/surgical))
		return MATERIAL_APPLICATION_SURGICAL
	if(ispath(build_path, /obj/item/tool))
		return MATERIAL_APPLICATION_TOOL
	if(ispath(build_path, /obj/item/material/armor_plating) || ispath(build_path, /obj/item/rig))
		return MATERIAL_APPLICATION_ARMOR
	if(ispath(build_path, /obj/item/clothing) || ispath(build_path, /obj/item/storage/backpack) || ispath(build_path, /obj/item/storage/belt) || ispath(build_path, /obj/item/storage/pouch))
		return MATERIAL_APPLICATION_SOFT_GOODS
	if(ispath(build_path, /obj/item/tank) || ispath(build_path, /obj/item/pipe))
		return MATERIAL_APPLICATION_PRESSURE
	if(ispath(build_path, /obj/item/reagent_containers))
		return MATERIAL_APPLICATION_CONTAINER
	if(ispath(build_path, /obj/item/stack/cable_coil))
		return MATERIAL_APPLICATION_CABLE
	if(ispath(build_path, /obj/item/light))
		return MATERIAL_APPLICATION_LIGHT
	if(ispath(build_path, /obj/item/robot_parts) || ispath(build_path, /obj/item/mecha_parts/part) || ispath(build_path, /obj/item/mecha_parts/component) || ispath(build_path, /obj/item/mecha_parts/chassis) || ispath(build_path, /obj/item/mecha_parts/fighter) || ispath(build_path, /obj/item/smes_coil))
		return MATERIAL_APPLICATION_MECHANICAL
	return explicit_application

/// The blueprint for a product: its type's own functional template when it declares
/// one (cells, tanks, special tools), else the application's generic template.
/proc/material_template_for_product(build_path /*: path */, application as text) /*returns: path*/
	build_path = saved_type_path(build_path) // a design product may be a VARIANT() reference
	var/obj/product /*: path /obj */ = build_path
	var/declared = ispath(build_path, /obj) ? initial(product.material_template) : null
	if(declared && !ispath(declared, /datum/material_template/bulk) && !ispath(declared, /datum/material_template/mix))
		return declared
	if(!application)
		return null
	var/datum/material_template/template = material_template_for_application(application)
	return template?.type

/datum/design_techweb/proc/inferred_material_application() as text
	return material_application_for_product(build_path, material_application)

/// Converts ordinary fixed material costs into configurable construction
/// parts. The total material quantity is preserved; role-appropriate defaults
/// make an immediately usable product. Non-material categories remain fixed.
/datum/design_techweb/proc/initialize_material_slots_from_costs() as null
	if(!ispath(build_path, /obj))
		return
	var/list/fixed_costs = list()
	var/list/material_cost_keys = list()
	for(var/key in materials)
		var/datum/material/material
		if(istype(key, /datum/material))
			material = key
		else if(istext(key))
			material = get_material_by_name(key)
		if(material)
			fixed_costs[material] = (fixed_costs[material] || 0) + materials[key]
			material_cost_keys += key
	if(!length(fixed_costs))
		return
	for(var/datum/material/material in fixed_costs)
		original_material_total += num_or_null(fixed_costs[material])
	var/application = inferred_material_application()
	if(!material_template)
		// A fixed recipe is preferable to fictional placeholder parts. Every
		// configurable family must have an explicit physical blueprint.
		if(!application)
			return
		var/total = 0
		for(var/datum/material/material in fixed_costs)
			total += fixed_costs[material]
		if(total < 1)
			return
		set_material_template(material_template_for_product(build_path, application))
		set_material_total(total)
		if(!material_template)
			return
	// Recognized blueprints replace abstract resource costs with the same total
	// quantity distributed across real parts and sensible standard materials.
	// Their standard configuration is therefore defined by the blueprint, not
	// by arbitrary legacy resource ingredients.
	for(var/key in material_cost_keys)
		remove_materials(key)
	set_material_application(application)
	standard_material_costs = list()
	var/datum/material_template/template = material_template_singleton(material_template)
	var/list/defaults /*: list(text = text) */ = template.resolve()
	var/list/amounts /*: list(text = num) */ = template.role_amounts(material_total)
	for(var/role in defaults)
		var/default_material = defaults[role]
		standard_material_costs[default_material] = (standard_material_costs[default_material] || 0) + amounts[role]

/// Returns the description of the design
/datum/design_techweb/proc/get_description() as text
	if(!isnull(desc))
		return desc
	var/obj/object_build_item_path /*: path /obj */ = saved_type_path(build_path)
	// A variant row may give the product its own description.
	var/list/row = istext(build_path) ? variant_vars(object_build_item_path, variant_key(build_path)) : null
	return row?["desc"] || initial(object_build_item_path.desc)

/datum/design_techweb/proc/create_item(target /*: /atom */, list/material_choices /*: list(text = text) */) as /obj
	// Material items (and material clothing) take a material key as their second
	// Initialize arg, so passing the chosen material makes the product be made of it.
	var/obj/product = variant_new(build_path, target)
	if(!material_template)
		return product
	if(!product.apply_material_construction(material_choices, material_template, material_total))
		spent(product)
		return null
	if(istype(product, /obj/item/material))
		var/obj/item/material/material_item = product
		var/datum/material/primary = product.primary_construction_material()
		if(primary)
			material_item.set_material(primary.name)
	return product

// Effective per-unit cost given the user's chosen construction materials.
/datum/design_techweb/proc/effective_materials(list/material_choices) as /list /*returns: list(text = num)*/
	if(!material_template)
		return materials
	var/list/out = materials.Copy()
	var/datum/material_template/template = material_template_singleton(material_template)
	var/list/resolved /*: list(text = text) */ = template.resolve(material_choices)
	if(!resolved)
		return null
	var/list/amounts /*: list(text = num) */ = template.role_amounts(material_total)
	for(var/role in resolved)
		var/datum/material/chosen = get_material_by_name(resolved[role])
		var/amount = amounts[role]
		if(chosen && amount > 0)
			out[chosen] = (out[chosen] || 0) + amount
	return out

// Is the chosen material a valid pick for this design (exists, and matches the class filter)?
/datum/design_techweb/proc/material_choice_valid(list/material_choices /*: list(text = text) */) as num
	if(!material_template)
		return TRUE
	var/datum/material_template/template = material_template_singleton(material_template)
	return !!template.resolve(material_choices)

// The techweb nodes that unlock this design: frozen definitions.

/// Designs are immutable round definitions in SSresearch.techweb_designs: shared.
REGISTRY_TYPE(/datum/design_techweb, registry_design_techweb)

/// The registered design D stands for (D itself when it is the table's entry for its id).
/proc/registry_design_techweb(datum/design_techweb/D) as /datum/design_techweb
	var/datum/design_techweb/entry = SSresearch?.techweb_designs[D.id]
	return entry == D ? D : null

/// A circuit board named by a VARIANT() reference shows as the machine its row builds, as a board named by a path does.
/datum/asset/spritesheet_batched/research_designs/product_of(build_path /*: path|text */)
	if(istext(build_path) && ispath(saved_type_path(build_path), /obj/item/circuitboard))
		return variant_initial(build_path, "build_path")
	return build_path

/// The research designs sheet's inputs: every design type.
/datum/asset/spritesheet_batched/research_designs/entry_sources()
	return subtypesof(/datum/design_techweb)

/// One design's icon.
/datum/asset/spritesheet_batched/research_designs/add_entry_for(datum/design_techweb/path)
	if(initial(path.id) == DESIGN_ID_IGNORE)
		return

	var/icon_file
	var/icon_state
	var/datum/icon_transformer/transform = null

	if(initial(path.research_icon) && initial(path.research_icon_state)) //If the design has an icon replacement skip the rest
		icon_file = path::research_icon
		icon_state = path::research_icon_state
	else
		// construct the icon and slap it into the resource cache
		var/atom/item /*: path /atom */ = product_of(initial(path.build_path))
		if (!ispath(item, /atom))
			return  // shouldn't happen, but just in case

		// circuit boards become their resulting machines or computers
		if (ispath(item, /obj/item/circuitboard))
			var/obj/item/circuitboard/C /*: path /obj/item/circuitboard */ = item
			var/machine = initial(C.build_path)
			if (machine)
				item = machine

		// GAGS icon short-circuit the rest of the checks
		// if (item::greyscale_config && item::greyscale_colors)
		// 	insert_icon(path::id, gags_to_universal_icon(item))
		// 	continue
		// else
		icon_file = item::icon

		icon_state = item::icon_state
		if(item::color)
			transform = color_transform(item::color)

		// computers (and snowflakes) get their screen and keyboard sprites
		if (ispath(item, /obj/machinery/computer) || ispath(item, /obj/machinery/power/solar_control))
			if(!transform)
				transform = new()
			var/obj/machinery/computer/C /*: path /obj/machinery/computer */ = item
			var/screen = initial(C.icon_screen)
			var/keyboard = initial(C.icon_keyboard)
			var/all_states = icon_states_fast(icon_file)
			if (screen && (screen in all_states))
				transform.blend_icon(uni_icon(icon_file, screen), ICON_OVERLAY)
			if (keyboard && (keyboard in all_states))
				transform.blend_icon(uni_icon(icon_file, keyboard), ICON_OVERLAY)

		// Materials are snowflakes that use blended colors for some stacks
		if(ispath(item, /obj/item/stack/material))
			var/obj/item/stack/material/mat = item
			if(mat::apply_colour && !mat::exotic_no_autolathe_reprint)
				var/datum/material/material = GET_MATERIAL_REF(mat::default_type)
				transform = color_transform(material::icon_colour)

	// A design whose build_path has no resolvable icon/state would make the
	// batched spritesheet generator hard-fail the entire batch ("Could not
	// find associated icon state for N/A"). Skip the bad entry rather than
	// taking down RND's whole design spritesheet. log_world (not stack_trace)
	// so the offending design is findable in dd.log without adding a runtime.
	if(!icon_file || !icon_state || !icon_exists("[icon_file]", icon_state))
		log_world("research_designs spritesheet: design [path] (id '[initial(path.id)]') has no resolvable icon (file='[icon_file]', state='[icon_state]'); skipping entry")
		return

	insert_icon(sanitize_css_class_name(initial(path.id)), uni_icon(icon_file, icon_state, transform=transform))
