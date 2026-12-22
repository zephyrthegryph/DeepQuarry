/// The mob this crafting menu belongs to (the holder's `crafting` var points back at us).
/datum/personal_crafting/New(mob/owner)
	..()
	rel_set(src, nameof(owner), owner)
	if(ismob(owner))
		observe(owner, /datum/notice/mob_client_login, src, then(PROC_REF(on_owner_login)))

/datum/personal_crafting/proc/on_owner_login(datum/notice/mob_client_login/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/mob/user = A.target
	create_mob_button(user, A.client)

/datum/personal_crafting/proc/create_mob_button(mob/user, client/CL) as null
	var/datum/hud/H = user.hud_used
	var/atom/movable/screen/craft/C = new()
	C.set_icon(H.ui_style)
	C.set_color(H.ui_color)
	C.set_alpha(H.ui_alpha)
	rel_add(H, nameof(H.other_important), C)
	CL.screen += C
	observe(C, /datum/notice/click, src, then(PROC_REF(on_button_click)))

/datum/personal_crafting
	var/mob/owner
	var/list/categories //: list(text = list(text)|text)

	var/cur_category = CAT_NONE as text
	var/cur_subcategory = CAT_NONE as text
	var/display_craftable_only = FALSE as num
	var/display_compact = TRUE as num
	var/tgui_category_hint as text|null

/* This is what procs do:
	get_environment - gets a list of things accessable for crafting by user
	get_surroundings - takes a list of things and makes a list of key-types to values-amounts of said type in the list
	check_contents - takes a recipe and a key-type list and checks if said recipe can be done with available stuff
	check_tools - takes recipe, a key-type list, and a user and checks if there are enough tools to do the stuff, checks bugs one level deep
	construct_item - takes a recipe and a user, call all the checking procs, calls do_after, checks all the things again, calls del_reqs, creates result, calls CheckParts of said result with argument being list returned by deel_reqs
	del_reqs - takes recipe and a user, loops over the recipes reqs var and tries to find everything in the list make by get_environment and delete it/add to parts list, then returns the said list
*/

// Returns a list of objects available
/datum/personal_crafting/proc/get_environment(atom/a, list/blacklist /*: list(path|text) */ = null, radius_range = 1 as num) as /list /*returns: list(/atom/movable)*/
	. = list()

	if(!isturf(a.loc))
		return

	for(var/atom/movable/AM in exterior_range(radius_range, a))
		if(/*(AM.flags_1 & HOLOGRAM_1)  ||*/ (blacklist && (AM.type in blacklist)))
			continue
		. += AM

// Returns an associative list containing the types of tools available, and the paths of objects available
/datum/personal_crafting/proc/get_surroundings(atom/a, list/blacklist /*: list(path|text) */=null) as /list /*returns: list(text = list(path = num)|list(text = num))*/
	. = list()
	.["tool_qualities"] = list() // List of tool types available
	.["other"] = list()          // List of reagents/material stacks available
	.["instances"] = list()      // List of /obj/items available, maybe?
	.["machinery"] = list()      // List of /obj/machinery available
	for(var/obj/object in get_environment(a, blacklist))
		if(isitem(object))
			var/obj/item/item = object
			LAZYADDASSOCLIST(.["instances"], item.type, item)
			if(istype(item, /obj/item/stack))
				var/obj/item/stack/stack = item
				.["other"][item.type] += stack.get_amount()
			else if(item.tool_qualities)
				.["tool_qualities"] |= item.tool_qualities
				.["other"][item.type] += 1
			else
				if(istype(item, /obj/item/reagent_containers))
					var/obj/item/reagent_containers/container = item
					if(container.is_open_container()) // this isn't exactly the same
						for(var/datum/reagent/reagent in container.reagents.reagent_list)
							.["other"][reagent.type] += reagent.volume
				.["other"][item.type] += 1
		else if (istype(object, /obj/machinery))
			LAZYADDASSOCLIST(.["machinery"], object.type, object)

/**
 * Check that the contents of the recipe meet the requirements.
 *
 * user: The /mob that initated the crafting.
 * R: The /datum/xform crafting recipe being attempted.
 * contents: List of items to search for R's reqs.
 */
/datum/personal_crafting/proc/check_contents(atom/a, datum/xform/R, list/contents) as num
	var/list/item_instances = contents["instances"]
	contents = contents["other"]


	var/list/requirements_list = list()

	// Process all requirements
	for(var/list/requirement /*: list(path = num) */ in R.reqs)
		var/satisfied = FALSE
		for(var/requirement_path in requirement)
			// Check we have the appropriate amount available in the contents list
			var/needed_amount = requirement[requirement_path]
			for(var/content_item_path in contents)
				// Right path and not blacklisted
				if(!ispath(content_item_path, requirement_path) || LAZYFIND(R.blacklist, content_item_path))
					continue

				needed_amount -= contents[content_item_path]
				if(needed_amount <= 0)
					break

			if(needed_amount > 0)
				continue

			// Store the instances of what we will use for R.check_requirements() for requirement_path
			var/list/instances_list = list()
			for(var/instance_path in item_instances)
				if(ispath(instance_path, requirement_path))
					instances_list += item_instances[instance_path]

			requirements_list[requirement_path] = instances_list
			satisfied = TRUE
			break
		if(!satisfied)
			return FALSE

	var/transformation/crafting/hooks = R.owner_of()
	return hooks.check_requirements(a, requirements_list)

/// Returns a boolean on whether the tool requirements of the input recipe are satisfied by the input source and surroundings.
/datum/personal_crafting/proc/check_tools(atom/source, datum/xform/R, list/surroundings) as num
	if(!length(R.tool_behaviors) && !length(R.tool_paths))
		return TRUE
	var/list/available_tools = list()
	var/list/present_qualities = list()

	for(var/obj/item/contained_item in contents_of(source))
		if(istype(contained_item, /obj/item/storage)) // cursed
			for(var/obj/item/subcontained_item in contents_of(contained_item))
				available_tools[subcontained_item.type] = TRUE
				for(var/behavior in subcontained_item.tool_qualities)
					present_qualities[behavior] = TRUE
		available_tools[contained_item.type] = TRUE
		for(var/behavior in contained_item.tool_qualities)
			present_qualities[behavior] = TRUE

	for(var/quality in surroundings["tool_behaviour"])
		present_qualities[quality] = TRUE

	for(var/path in surroundings["other"])
		available_tools[path] = TRUE

	for(var/required_quality in R.tool_behaviors)
		if(present_qualities[required_quality])
			continue
		return FALSE

	for(var/required_path in R.tool_paths)
		if(is_path_in_list(required_path, available_tools))
			continue
		return FALSE

	return TRUE

/datum/personal_crafting/proc/check_reagents(atom/source, datum/xform/R, list/surroundings) as num
	var/list/reagents = surroundings["other"]
	for(var/requirement_path in R.chem_catalysts)
		if(reagents[requirement_path] < LAZYACCESS(R.chem_catalysts, requirement_path))
			return FALSE
	return TRUE

/datum/personal_crafting/proc/check_machinery(atom/source, datum/xform/R, list/surroundings) as num
	var/list/machines = surroundings["machinery"]
	for(var/machinery_path in R.machinery)
		if(!machines[machinery_path])//We don't care for volume with machines, just if one is there or not
			return FALSE
	return TRUE

/datum/personal_crafting/proc/check_requirements(atom/source, datum/xform/R, list/surroundings) as text
	if(!check_contents(source, R, surroundings))
		return ", missing component."
	if(!check_tools(source, R, surroundings))
		return ", missing tool."
	if(!check_reagents(source, R, surroundings))
		return ", missing reagents."
	if(!check_machinery(source, R, surroundings))
		return  ", missing machinery."
	return

/// Can `R` be crafted now, before the timed part starts? Returns the text of the failure, or null.
/datum/personal_crafting/proc/craft_precheck(atom/a, datum/xform/R, list/material_choices) as text
	var/list/surroundings = get_surroundings(a,R.blacklist)
	. = check_requirements(a, R, surroundings)
	if(.)
		return
	var/datum/material_template/blueprint = material_template_singleton(R.material_template)
	var/list/resolved_materials /*: list(text = text) */ = blueprint?.resolve(material_choices)
	if(blueprint && (!resolved_materials || !crafting_materials_available(surroundings, R, resolved_materials)))
		return ", missing selected construction material."

	if(R.one_per_turf)
		for(var/content in get_turf(a))
			if(istype(content, R.result))
				return ", object already present."
	return null

/datum/personal_crafting/proc/construct_item_checked(atom/a, datum/xform/R, list/material_choices) /*returns: text|/atom/movable*/
	var/datum/material_template/blueprint = material_template_singleton(R.material_template)
	var/list/resolved_materials /*: list(text = text) */ = blueprint?.resolve(material_choices)
	var/list/surroundings = get_surroundings(a, R.blacklist)
	. = check_requirements(a, R, surroundings)
	if(.)
		return
	if(blueprint && !crafting_materials_available(surroundings, R, resolved_materials))
		return ", selected construction material changed."

	var/list/parts = del_reqs(R, a)
	if(blueprint)
		consume_crafting_materials(surroundings, R, resolved_materials)
	var/atom/movable/I = new R.result (get_turf(a.loc))
	I.CheckParts(parts, R)
	if(blueprint && isobj(I))
		var/obj/product = I
		product.apply_material_construction(resolved_materials, R.material_template, R.material_total)
	return I //Send the item back to whatever called this proc so it can handle whatever it wants to do with the new item

/// Sheets of each chosen material a recipe's blueprint needs.
/datum/personal_crafting/proc/crafting_sheets_needed(datum/xform/R, list/resolved) as /list /*returns: list(text = num)*/
	var/list/needed = list()
	var/datum/material_template/blueprint = material_template_singleton(R.material_template)
	var/list/amounts /*: list(text = num) */ = blueprint.role_amounts(R.material_total)
	for(var/role in resolved)
		needed[resolved[role]] = (needed[resolved[role]] || 0) + CEILING(amounts[role] / SHEET_MATERIAL_AMOUNT, 1)
	return needed

/datum/personal_crafting/proc/crafting_materials_available(list/surroundings, datum/xform/R, list/resolved /*: list(text = text) */) as num
	var/list/needed = crafting_sheets_needed(R, resolved)
	var/list/instances = surroundings["instances"]
	for(var/instance_path in instances)
		for(var/obj/item/stack/material/stock in instances[instance_path])
			if(stock.material?.name in needed)
				needed[stock.material.name] -= stock.get_amount()
	for(var/material_id in needed)
		if(needed[material_id] > 0)
			return FALSE
	return TRUE

/datum/personal_crafting/proc/consume_crafting_materials(list/surroundings, datum/xform/R, list/resolved /*: list(text = text) */) as null
	var/list/needed = crafting_sheets_needed(R, resolved)
	var/list/instances = surroundings["instances"]
	for(var/instance_path in instances)
		for(var/obj/item/stack/material/stock in instances[instance_path])
			var/material_id = stock.material?.name
			if(!material_id || needed[material_id] <= 0)
				continue
			var/used = min(stock.get_amount(), needed[material_id])
			stock.use(used)
			needed[material_id] -= used

/*Del reqs works like this:

	Loop over reqs var of the recipe
	Set var amt to the value current cycle req is pointing to, its amount of type we need to delete
	Get var/surroundings list of things accessable to crafting by get_environment()
	Check the type of the current cycle req
		If its reagent then do a while loop, inside it try to locate() reagent containers, inside such containers try to locate needed reagent, if there isn't remove thing from surroundings
			If there is enough reagent in the search result then delete the needed amount, create the same type of reagent with the same data var and put it into deletion list
			If there isn't enough take all of that reagent from the container, put into deletion list, substract the amt var by the volume of reagent, remove the container from surroundings list and keep searching
			While doing above stuff check deletion list if it already has such reagnet, if yes merge instead of adding second one
		If its stack check if it has enough amount
			If yes create new stack with the needed amount and put in into deletion list, substract taken amount from the stack
			If no put all of the stack in the deletion list, substract its amount from amt and keep searching
			While doing above stuff check deletion list if it already has such stack type, if yes try to merge them instead of adding new one
		If its anything else just locate() in in the list in a while loop, each find --s the amt var and puts the found stuff in deletion loop

	Then do a loop over parts var of the recipe
		Do similar stuff to what we have done above, but now in deletion list, until the parts conditions are satisfied keep taking from the deletion list and putting it into parts list for return

	After its done loop over deletion list and delete all the shit that wasn't taken by parts loop

	del_reqs return the list of parts resulting object will receive as argument of CheckParts proc, on the atom level it will add them all to the contents, on all other levels it calls ..() and does whatever is needed afterwards but from contents list already
*/

/datum/personal_crafting/proc/del_reqs(datum/xform/R, atom/a) as /list /*returns: record(items = list(/obj/item), reagents = /datum/reagents|null)*/
	var/list/surroundings /*: list(/atom/movable) */ = get_environment(a)
	var/list/parts = list("items" = list())
	if(R.get_parts_reagents_volume())
		parts["reagents"] = new /datum/reagents(R.get_parts_reagents_volume()) // Datums don't have create_reagents()
	var/list/requirements = list()
	if(R.reqs)
		for(var/list/L /*: list(path = num) */ in R.reqs)
			requirements += L
	if(R.machinery)
		requirements += R.machinery

	// Try to find everything that was actually used to craft
	for(var/path_key in requirements)
		var/amt = requirements[path_key]
		if(amt <= 0)//since machinery can have 0 aka CRAFTING_MACHINERY_USE - i.e. use it, don't consume it!
			continue

		// If the path is in R.parts, we want to grab those to stuff into the product
		var/amt_to_transfer = 0
		if(is_path_in_list(path_key, R.parts))
			amt_to_transfer = LAZYACCESS(R.parts, path_key)


		// Reagent: gotta go sniffing in all the beakers
		if(ispath(path_key, /datum/reagent))
			var/datum/reagent/reagent /*: path /datum/reagent */ = path_key
			var/id = initial(reagent.id)

			for(var/obj/item/reagent_containers/RC in surroundings)
				// Found everything we need
				if(amt <= 0 && amt_to_transfer <= 0)
					break

				// If we need to keep any to put in the new object, pull it out
				if(amt_to_transfer > 0)
					var/A = RC.reagents.trans_id_to(parts["reagents"], id, amt_to_transfer)
					amt_to_transfer -= A
					amt -= A

				// If we need to consume some amount of it
				if(amt > 0)
					var/datum/reagent/RG = RC.reagents.get_reagent(id)
					var/A = min(RG.volume, amt)
					RC.reagents.remove_reagent(id, A)
					amt -= A

		// Material stacks may have to accumulate across multiple stacks
		else if(ispath(path_key, /obj/item/stack))
			for(var/obj/item/stack/S in surroundings)
				if(amt <= 0 && amt_to_transfer <= 0)
					break

				// This could put 50 stacks in an object but frankly so long as the amount's right we don't care
				if(amt_to_transfer > 0)
					var/obj/item/stack/split = S.split(amt_to_transfer)
					if(istype(split))
						parts["items"] += split
						amt_to_transfer -= split.get_amount()
						amt -= split.get_amount()

				if(amt > 0)
					var/A = min(amt, S.get_amount())
					if(S.use(A))
						amt -= A


		else // Just a regular item. Find them all and delete them
			for(var/atom/movable/I in surroundings)
				if(amt <= 0 && amt_to_transfer <= 0)
					break

				if(!istype(I, path_key))
					continue

				// Special case: the reagents may be needed for other recipes
				if(istype(I, /obj/item/reagent_containers))
					var/obj/item/reagent_containers/RC = I
					if(RC.reagents.total_volume > 0)
						continue

				// We're using it for something
				amt--

				// Prepare to stuff inside product, don't delete it
				if(is_path_in_list(path_key, R.parts))
					parts["items"] += I
					amt_to_transfer--
					continue

				// Snowflake handling of reagent containers and storage atoms.
				// If we consumed them in our crafting, we should dump their contents out before qdeling them.
				if(istype(I, /obj/item/reagent_containers))
					var/obj/item/reagent_containers/container = I
					container.reagents.clear_reagents()
				else if(istype(I, /obj/item/storage))
					var/obj/item/storage/container = I
					container.spill()
					container.close_all()
				spent(I)
	return parts

/datum/personal_crafting/proc/on_button_click(datum/notice/click/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/user = A.user
	if(user == owner)
		tgui_interact(user)

//For the UI related things we're going to assume the user is a mob rather than typesetting it to an atom as the UI isn't generated if the parent is an atom

/datum/personal_crafting/ui_opening(mob/user, datum/tgui/ui)
	set_cur_category(categories[1])
	if(islist(categories[cur_category]))
		var/list/subcats = categories[cur_category]
		set_cur_subcategory(text_or_null(subcats[1]))
	else
		set_cur_subcategory(CAT_NONE)

/datum/personal_crafting/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["display_craftable_only"] = display_craftable_only
	var/list/merged_1 = ui_data_datum_personal_crafting(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/personal_crafting's window data.
/datum/personal_crafting/proc/ui_data_datum_personal_crafting(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	// ANNOYING. We won't know what category will be on top (and thus first selected) in the UI
	// until we crunch all the resources in ui_static_data. So it just sets a hint and we
	// consume it and set the category on the first UI open
	if(tgui_category_hint)
		set_cur_category(tgui_category_hint)
		set_tgui_category_hint(null)
		if(islist(categories[cur_category]))
			var/list/subcats = categories[cur_category]
			set_cur_subcategory(text_or_null(subcats[1]))
		else
			set_cur_subcategory(CAT_NONE)

	var/list/data = list()
	data["busy"] = op_claimed(src)
	var/list/material_choices = list()
	var/list/seen_materials = list()
	var/list/surroundings = get_surroundings(user)
	var/list/nearby_instances = surroundings["instances"]
	for(var/instance_path in nearby_instances)
		for(var/obj/item/stack/material/stock in nearby_instances[instance_path])
			var/datum/material/material = stock.material
			if(!material)
				continue
			var/list/existing = seen_materials[material.name]
			if(existing)
				existing["sheets"] += stock.get_amount()
				continue
			var/list/choice = material_choice_tgui(material, stock.get_amount() * SHEET_MATERIAL_AMOUNT)
			seen_materials[material.name] = choice
			material_choices += list(choice)
	data["materialChoices"] = material_choices

	var/list/craftability /*: list(text = null|num) */ = list()
	for(var/datum/xform/R as anything in crafting_recipes())

		if(!R.always_available && !(R.rule_type in user?.mind?.learned_recipes)) //User doesn't actually know how to make this.
			continue

		if((R.category != cur_category) || (R.subcategory != cur_subcategory))
			continue

		var/can_craft = check_contents(user, R, surroundings)
		if(can_craft && R.material_template)
			var/datum/material_template/recipe_blueprint = material_template_singleton(R.material_template)
			var/list/defaults /*: list(text = text) */ = recipe_blueprint.resolve()
			can_craft = defaults && crafting_materials_available(surroundings, R, defaults)
		craftability["[handle_text(handle_of(R))]"] = can_craft

	data["craftability"] = craftability
	return data

/datum/personal_crafting/ui_static_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()

	var/list/crafting_recipes = list()
	for(var/datum/xform/R as anything in crafting_recipes())

		if(!R.always_available && !(R.rule_type in user?.mind?.learned_recipes)) //User doesn't actually know how to make this.
			continue

		if(isnull(crafting_recipes[R.category]))
			crafting_recipes[R.category] = list()

		if(R.subcategory == CAT_NONE)
			crafting_recipes[R.category] += list(build_recipe_data(R))
		else
			if(isnull(crafting_recipes[R.category][R.subcategory]))
				crafting_recipes[R.category][R.subcategory] = list()
				crafting_recipes[R.category]["has_subcats"] = TRUE
			crafting_recipes[R.category][R.subcategory] += list(build_recipe_data(R))

	if(crafting_recipes.len)
		set_tgui_category_hint(text_or_null(crafting_recipes[1]))

	data["crafting_recipes"] = crafting_recipes
	return data

UI_SCHEMA(crafting_recipe, row(name = schema_text(), ref = num(), req_text = schema_text(), catalyst_text = schema_text(), tool_text = schema_text(), material_slots = list_of(row(role = schema_text(), label = schema_text(), amount = num(), defaultMaterial = nullable(schema_text()), optional = bool(), description = nullable(schema_text())))))

CAPABILITIES(/datum/personal_crafting)
	per_type(nameof(categories), PROC_REF(build_categories), copy_on_write = TRUE)
	ref_one(nameof(owner), /mob)
	op("toggle_recipes", ui_act(), then(PROC_REF(ui_act_toggle_recipes)))
	op("toggle_compact", ui_act(), then(PROC_REF(ui_act_toggle_compact)))
	interface("PersonalCrafting", state = nameof(GLOB.tgui_not_incapacitated_turf_state))
	ui_shape(display_craftable_only = bool(), busy = bool(), materialChoices = list_of(lathe_material_choice()), craftability = map_of(schema_text(), bool()), crafting_recipes = map_of(schema_text(), one_of(list_of(crafting_recipe()), map_of(schema_text(), one_of(list_of(crafting_recipe()), num()))))) // a category holds its recipe list, or its subcategories' lists beside a has_subcats flag
	// Crafting takes the recipe's time, standing still; the component is claimed (busy) until it ends.
	op("make", ui_act("make", arg("materialSlots"), arg("recipe", schema_ref())), claims(), starts(PROC_REF(make_started)), wait(PROC_REF(make_time)), on_interrupt(PROC_REF(make_interrupted)), then(PROC_REF(make_done)))
	op("set_category", ui_act("set_category", arg("category", schema_text(4096)), arg("subcategory", schema_text(4096))), then(PROC_REF(ui_act_set_category)))

/datum/personal_crafting/proc/ui_act_toggle_recipes(datum/act/op/A) as num
	set_display_craftable_only(!display_craftable_only)
	return OP_OK

/datum/personal_crafting/proc/ui_act_toggle_compact(datum/act/op/A) as num
	set_display_compact(!display_compact)
	return OP_OK

/datum/personal_crafting/proc/ui_act_set_category(datum/act/op/A, category as text, subcategory as text) as num
	set_cur_category(category)
	set_cur_subcategory(subcategory || "")
	. = TRUE

/// The recipe the window sent, or null when it is not one of the known recipes.
/datum/personal_crafting/proc/make_recipe(datum/act/op/A) as /datum/xform
	var/datum/xform/R = A.arg("recipe")
	if(isnull(R) || !(R in crafting_recipes()))
		return null
	return R

/// How long the recipe takes.
/datum/personal_crafting/proc/make_time(datum/act/op/A) as num
	var/datum/xform/R = make_recipe(A)
	return R ? R.build_time : 0

/// The craft begins: what is missing now is said at once and nothing starts.
/datum/personal_crafting/proc/make_started(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	var/datum/xform/R = make_recipe(A)
	if(!R)
		return MSG(req_silent)
	var/failure = craft_precheck(user, R, A.arg("materialSlots"))
	if(failure)
		make_finished(user, R, failure)
		tgui_interact(user)
		return MSG(req_silent)
	tgui_interact(user)

/// The user moved or lost the craft some other way: a failed construction.
/datum/personal_crafting/proc/make_interrupted(datum/act/op/A) as null
	var/datum/xform/R = make_recipe(A)
	if(R)
		make_finished(A.actor, R, ".")
	tgui_interact(A.actor)

/// The time is up: the item, or the text of why it failed.
/datum/personal_crafting/proc/make_done(datum/act/op/A, materialSlots, recipe) as null
	var/mob/user = A.actor
	var/datum/xform/R = make_recipe(A)
	if(!R)
		return
	make_finished(user, R, construct_item_checked(user, R, materialSlots))
	tgui_interact(user)

/// The end of a craft: the item, or the text of why it failed.
/datum/personal_crafting/proc/make_finished(mob/user, datum/xform/TR, atom/movable/result) as null
	if(!istext(result)) //We made an item and didn't get a fail message
		if(ismob(user) && isitem(result)) //In case the user is actually possessing a non mob like a machine
			user.put_in_hands(result)
		else
			result.forceMove(user.drop_location())
		to_chat(user, span_notice("[TR.name] constructed."))
		var/transformation/crafting/hooks = TR.owner_of()
		hooks.on_craft_completion(user, result)
	else
		to_chat(user, span_warning("Construction failed[result]"))

/datum/personal_crafting/proc/build_recipe_data(datum/xform/R) as /list /*returns: list(text = json)*/
	var/list/data = list()
	data["name"] = R.name
	data["ref"] = handle_of(R)
	var/list/req_text /*: list(text) */ = list()
	var/list/tool_list /*: list(null|text) */ = list()
	var/list/catalyst_text /*: list(text) */ = list()

	for(var/list/req /*: list(path = num) */ in R.reqs)
		var/list/L /*: list(text) */ = list()
		for(var/atom/req_atom as anything in req)
			//We just need the name, so cheat-typecast to /atom for speed (even tho Reagents are /datum they DO have a "name" var)
			//Also these are typepaths so sadly we can't just do "[a]"
			L += "[req[req_atom]] [initial(req_atom.name)]"
		req_text += L.Join(" OR ")

	for(var/obj/machinery/content as anything in R.machinery)
		req_text += "[LAZYACCESS(R.reqs, content)] [initial(content.name)]"
	if(R.additional_req_text)
		req_text += R.additional_req_text
	data["req_text"] = req_text.Join(", ")

	for(var/atom/req_catalyst as anything in R.chem_catalysts)
		catalyst_text += "[LAZYACCESS(R.chem_catalysts, req_catalyst)] [initial(req_catalyst.name)]"
	data["catalyst_text"] = catalyst_text.Join(", ")

	for(var/required_quality in R.tool_behaviors)
		tool_list += required_quality
	for(var/obj/item/required_path as anything in R.tool_paths)
		tool_list += initial(required_path.name)
	data["tool_text"] = tool_list.Join(", ")
	data["material_slots"] = material_slots_tgui(material_template_singleton(R.material_template), R.material_total)

	return data

//Mind helpers

// Screen objects
/atom/movable/screen/craft
	name = "crafting menu"
	icon = 'icons/mob/screen/midnight.dmi'
	icon_state = "craft"
	screen_loc = ui_smallquad

/mob/living/carbon/human/var/datum/personal_crafting/crafting

/datum/personal_crafting/proc/build_categories() as /list /*returns: list(text = list(text)|text)*/
	return list(
					CAT_WEAPONRY = list(
						CAT_WEAPON,
						CAT_AMMO,
					),
					CAT_ROBOT = CAT_NONE,
					CAT_MISC = CAT_NONE,
					CAT_PRIMAL = CAT_NONE,
					CAT_FOOD = list(
						CAT_BREAD,
						CAT_BURGER,
						CAT_CAKE,
						CAT_EGG,
						CAT_ICE,
						CAT_MEAT,
						CAT_MISCFOOD,
						CAT_PASTRY,
						CAT_PIE,
						CAT_PIZZA,
						CAT_SALAD,
						CAT_SANDWICH,
						CAT_SOUP,
						CAT_SPAGHETTI,
					),
					CAT_DRINK = CAT_NONE,
					CAT_CLOTHING = CAT_NONE,
				)
