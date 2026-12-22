// The R&D production machines: the protolathe, the circuit imprinter and the department protolathes (doc/rewrite/final_api.html section 16,
// doc/rewrite/conversion_guide.md).
//
// ONE CAPABILITIES list adds to the R&D base (rdmachines.dm) what a production machine is: a fabricator (fabricator(): the build button, its
// refusals, the run, where builds drop, the sheets button, examine) over its material store (its own, or an ore silo it links to), its window,
// and the techweb designs it follows. The imperative parts below are its own: which designs it knows and how long one takes, the window's data,
// the store's insertion animation and the look.

/obj/machinery/rnd/production
	name = "technology fabricator"
	desc = "Makes researched and prototype items with materials and energy."
	/// Energy cost per full stack of materials spent. Material insertion is 40% of this.

	/// The efficiency coefficient. Material costs and print times are multiplied by this number;
	var/efficiency_coeff = 1 as num
	/// The material storage used by this fabricator.
	var/datum/remote_materials/materials
	/// Which departments are allowed to process this design
	var/allowed_department_flags = ALL as num
	/// Icon state when production has started
	var/production_animation as text|null
	/// The types of designs this fabricator can print.
	var/allowed_buildtypes = NONE as num
	/// All designs in the techweb that can be fabricated by this machine, since the last update.
	var/list/datum/design_techweb/available_designs
	/// What color is this machine's stripe? Leave null to not have a stripe.
	var/stripe_color = null as text|null
	///direction we output onto (if 0, on top of us)
	var/drop_direction = 0 as num
	///looping sound for printing items
	var/datum/looping_sound/lathe_print/print_sound
	/// The print run under way (fabricator()), owned while it runs.
	var/datum/fab_run/print_run


CAPABILITIES(/obj/machinery/rnd/production)
	setup(PROC_REF(configure_initial_parts))
	configure(uses_power(active = 5000))
	owns_one(nameof(materials), /datum/remote_materials, starts = PROC_REF(make_remote_materials))
	owns_one(nameof(print_sound), /datum/looping_sound/lathe_print, starts = PROC_REF(make_print_sound))
	owns_one(nameof(print_run), /datum/fab_run)
	fabricator(buildtypes = nameof(allowed_buildtypes), efficiency = nameof(efficiency_coeff), knows = PROC_REF(knows_design),
		build_time = PROC_REF(design_build_time), department = DEPARTMENT_RESEARCH, eject = TRUE, eject_power = TRUE)
	examine_line(PROC_REF(build_time_text))
	interface("Fabricator")
	extend("ui_open", needs(req_is(STAT_DISABLED, FALSE, because = MSG(rnd/disabled))))
	ui_shape(busy = bool(), materials = list_of(lathe_material()), materialChoices = list_of(lathe_material_choice()), onHold = bool(), SHEET_MATERIAL_AMOUNT = num(), designs = map_of(schema_text(), fabricator_design()), fabName = schema_text())

/// Its link to the ore silo (owns_one(starts =)): only a machine the map places links to the silo.
/obj/machinery/rnd/production/proc/make_remote_materials(current /*: /datum|path|null */, mapload as num) as /datum/remote_materials
	return new /datum/remote_materials(src, mapload, mat_container_events = list((/datum/notice/matcontainer_item_consumed) = then(TYPE_PROC_REF(/obj/machinery/rnd/production, local_material_insert))))

/obj/machinery/rnd/production/proc/configure_initial_parts() as null
	default_apply_parts()
	RefreshParts()

/obj/machinery/rnd/production/proc/make_print_sound(current /*: /datum|path|null */) as /datum/looping_sound/lathe_print
	return new /datum/looping_sound/lathe_print(list(src), FALSE)

/obj/machinery/rnd/production/proc/build_time_text(datum/act/A) as text
	return span_notice("Build time at <b>[efficiency_coeff * 100]%</b>.")

// ---- the look ----

/// Its open panel and its work have their own states; a department lathe wears its stripe.
/obj/machinery/rnd/production/draw(datum/look/look)
	..()
	look.hide(LOOK_PANEL_OPEN)
	var/open = panel_open(src)
	if(open)
		look.state("[initial(icon_state)]_t")
	else if(production_animation && fabricator_printing(src))
		look.state(production_animation)
	else
		look.state(initial(icon_state))
	if(stripe_color)
		look.overlay(production_stripe(stripe_color, open))

/// A department lathe's stripe in its colour, open or shut (one shared appearance per colour and state).
/proc/production_stripe(color as text, open) as /mutable_appearance
	var/static/list/stripes /*: list(text = /mutable_appearance) */ = list()
	var/key = "[color][open ? "_t" : ""]"
	var/mutable_appearance/stripe = stripes[key]
	if(!stripe)
		stripe = mutable_appearance('icons/obj/machines/research_vr.dmi', "protolathe_stripe[open ? "_t" : ""]")
		stripe.color = color
		stripes[key] = stripe
	return stripe

// ---- the techweb ----

/obj/machinery/rnd/production/connect_techweb(datum/techweb/new_techweb)
	if(stored_research)
		unobserve(stored_research, /datum/notice/techweb_add_design, src)
	return ..()

/obj/machinery/rnd/production/on_connected_techweb()
	. = ..()
	observe(stored_research, /datum/notice/techweb_add_design, src, then(TYPE_PROC_REF(/obj/machinery/rnd/production, on_techweb_update)))
	update_designs()

/// Updates the list of designs this fabricator can print.
/obj/machinery/rnd/production/proc/update_designs() as null
	PROTECTED_PROC(TRUE)
	var/previous_design_count = LAZYLEN(available_designs)
	clear_available_designs()
	for(var/design_id in stored_research.researched_designs)
		var/datum/design_techweb/design = SSresearch.techweb_design_by_id(design_id)
		if(design.build_type & allowed_buildtypes)
			include_available_designs(design)
	var/design_delta = LAZYLEN(available_designs) - previous_design_count
	if(design_delta > 0)
		atom_say("Received [design_delta] new design[design_delta == 1 ? "" : "s"].")
		play_sfx(src, SFX_MACHINES_TWOBEEP)

/// Designs come and go in bursts: one refresh two seconds after the first of them.
/obj/machinery/rnd/production/proc/on_techweb_update(datum/act/notice/A) as null
	if(!after_pending(src, "techweb_designs"))
		after(src, 2 SECONDS, PROC_REF(update_designs), key = "techweb_designs")

/// A lathe's hacked designs went (a hack pulse ran out): the window of whoever pulsed the wire shows it.
/obj/machinery/rnd/production/proc/lathe_hack_ran_out(datum/act/A) as null
	update_tgui_static_data(wires_last_user(src))

// ---- the fabricator's questions ----

/// It knows a researched design its department may make; a hacked design only while hacked.
/obj/machinery/rnd/production/proc/knows_design(datum/design_techweb/D) as num
	if(!stored_research || !LAZYACCESS(stored_research.researched_designs, D.id))
		return FALSE
	if(!isnull(allowed_department_flags) && !(D.departmental_flags & allowed_department_flags))
		return FALSE
	return hacked || !(RND_CATEGORY_HACKED in D.category)

/// One item of `D` takes this long: faster with better manipulators.
/obj/machinery/rnd/production/proc/design_build_time(datum/design_techweb/D) as num
	return (D.construction_time * D.lathe_time_factor * efficiency_coeff) ** 0.8

// ---- the store ----

/**
 * Consumes power for the item inserted either into silo or local storage.
 * Arguments
 *
 * * obj/item/item_inserted - the item to process
 * * list/mats_consumed - list of mats consumed
 * * amount_inserted - amount of material actually processed
 */
/obj/machinery/rnd/production/proc/process_item(obj/item/item_inserted, list/mats_consumed /*: list(/datum/material) */, amount_inserted as num) as null
	PRIVATE_PROC(TRUE)

	//we use initial(active_power_usage) because higher tier parts will have higher active usage but we have no benifit from it
	if(use_power_oneoff(ROUND_UP((amount_inserted / (MAX_STACK_SIZE * SHEET_MATERIAL_AMOUNT)) * 0.4 * power_of_type(type).active)))
		var/datum/material/highest_mat_ref

		var/highest_mat = 0
		for(var/datum/material/mat as anything in mats_consumed)
			var/present_mat = mats_consumed[mat]
			if(present_mat > highest_mat)
				highest_mat = present_mat
				highest_mat_ref = mat

		flick_animation(highest_mat_ref)
/**
 * Plays an visual animation when materials are inserted
 * Arguments
 *
 * * mat - the material ref we are trying to animate on the machine
 */
/obj/machinery/rnd/production/proc/flick_animation(datum/material/mat_ref) as null
	PROTECTED_PROC(TRUE)
	SHOULD_CALL_PARENT(FALSE)

	//first play the insertion animation
	flick_overlay_view_atom(material_insertion_animation(mat_ref), 1 SECONDS)

	//now play the progress bar animation
	flick_overlay_view_atom(mutable_appearance('icons/obj/machines/research_vr.dmi', "protolathe_progress"), 1 SECONDS)

///When materials are instered into local storage
/obj/machinery/rnd/production/proc/local_material_insert(datum/act/notice/N) as null
	var/datum/notice/matcontainer_item_consumed/event = N
	process_item(event.item, event.mats_consumed, event.material_amount)

/obj/machinery/rnd/production/RefreshParts()
	. = ..()
	var/total_storage = get_part_rating(/obj/item/stock_parts/matter_bin) * 37.5 * SHEET_MATERIAL_AMOUNT
	materials.set_local_size(total_storage)
	set_efficiency_coeff(compute_efficiency())

///Computes this machines cost efficiency based on the available parts
/obj/machinery/rnd/production/proc/compute_efficiency() as num
	PROTECTED_PROC(TRUE)
	return 1.2 - get_part_rating(/obj/item/stock_parts/manipulator) * 0.1

// ---- the window ----

/obj/machinery/rnd/production/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/spritesheet_batched/sheetmaterials),
		get_asset_datum(/datum/asset/spritesheet_batched/research_designs)
	)

/obj/machinery/rnd/production/ui_static_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = ..()
	var/list/designs = list()
	for(var/datum/design_techweb/design in available_designs)
		if(knows_design(design))
			designs[design.id] = fabricator_design_row(design, efficiency_coeff)
	data["designs"] = designs
	data["fabName"] = name
	data["SHEET_MATERIAL_AMOUNT"] = SHEET_MATERIAL_AMOUNT
	var/list/material_data = present_tgui_static_data(materials.mat_container(), user)
	if(material_data)
		data += material_data
	return data

/obj/machinery/rnd/production/ui_data(datum/act/eval/A)
	var/list/data = list(
		"busy" = !!fabricator_printing(src),
		// Loaded materials offered in the per-design material picker (selectable designs).
		"materialChoices" = lathe_material_choice_list(materials?.mat_container()),
		"onHold" = FALSE,
	)
	data["materials"] = materials.mat_container()?.material_list_data(A.actor) || list()
	return data

// Shared: loaded materials (>= 1 sheet) offered in a lathe's per-design material
// picker. Used by both the protolathe family and the autolathe.
/proc/lathe_material_choice_list(datum/material_container/cont) as /list /*returns: list(list(text = json))*/
	var/list/out = list()
	if(!istype(cont))
		return out
	for(var/datum/material/mat as anything in cont.materials)
		var/amount = cont.materials[mat]
		if(amount < SHEET_MATERIAL_AMOUNT)
			continue
		out += list(material_choice_tgui(mat, amount))
	return out

UI_SCHEMA(lathe_material_choice, row(id = schema_text(), label = schema_text(), sheets = int(), color = schema_text(), layers = list_of(row(role = schema_text(), name = schema_text(), share = num())), responses = list_of(schema_text()), card = list_of(row(name = schema_text(), value = num(), breakdown = list_of(row(label = schema_text(), delta = num())))), strength = num(), weight = num(), toughness = num(), conductivity = num(), heatResistance = num(), corrosionResistance = num(), pressureLimit = num(), resistivity = num(), criticalTemperature = num(), criticalCurrentDensity = num(), specificHeat = num(), phaseCapacity = num(), phaseTemperature = num(), dielectricStrength = num(), meltingPoint = num()))

/// One canonical material presentation for lathes and hand crafting.
/proc/material_choice_tgui(datum/material/mat, amount as num) as /list /*returns: list(text = json)*/
	return list(
			"id" = mat.name,
			"label" = mat.display_name || mat.name,
			"sheets" = round(amount / SHEET_MATERIAL_AMOUNT),
			"color" = mat.icon_colour || "#aaaaaa",
			"layers" = list(),
			"responses" = mat.material_response_summary(),
			"card" = mat.card_rows(),
			"strength" = round(mat.strength),
			"weight" = round(mat.weight),
			"toughness" = round(mat.toughness),
			"conductivity" = round(mat.conductivity),
			"heatResistance" = round(mat.heat_resistance),
			"corrosionResistance" = round(mat.corrosion_resistance),
			"pressureLimit" = round(mat.pressure_limit(MATERIAL_PIPE_REFERENCE_RADIUS, MATERIAL_PIPE_REFERENCE_THICKNESS, T20C) / ONE_ATMOSPHERE, 0.1),
			"resistivity" = mat.electrical_resistivity(),
			"criticalTemperature" = mat.critical_temperature(),
			"criticalCurrentDensity" = mat.critical_current_density(),
			"specificHeat" = mat.specific_heat(),
			"phaseCapacity" = mat.phase_change_capacity(),
			"phaseTemperature" = mat.phase_change_temperature(),
			"dielectricStrength" = mat.dielectric_strength(),
			"meltingPoint" = mat.melting_point(),
		)
