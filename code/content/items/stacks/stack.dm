/* Stack type objects!
 * Contains:
 * 		Stacks
 * 		Recipe datum
 * 		Recipe list datum
 */

/*
 * Stacks
 */

/obj/item/stack
	gender = PLURAL
	icon = 'icons/obj/stacks_ch.dmi' // materials update
	/// A shared recipe table of /datum/xform recipes and /datum/xform_group sub-lists (the material or stack_own_recipes() holds it; never owned or cleared by the stack).
	var/tmp/list/recipes //: list(/datum/xform|/datum/xform_group)
	var/singular_name as text|null
	var/amount = 1 as num
	var/max_amount as num|null //also see stack recipes initialisation, param "max_res_amount" must be equal to this max_amount
	var/stacktype /* determines whether different stack types can merge */ //: path|text|null
	var/build_type = null /* used when directly applied to a turf */ //: path|null
	var/uses_charge = 0 as num
	var/list/charge_costs = null //: list(num)
	/// The robot module's matter synths this stack draws on (relation list; the module owns them).
	var/list/datum/matter_synth/synths = null
	var/no_variants = TRUE as num // Determines whether the item should update it's sprites based on amount.

	var/pass_color = FALSE as num // Will the item pass its own color var to the created item? Dyed cloth, wood, etc.
	var/strict_color_stacking = FALSE as num // Will the stack merge with other stacks that are different colors? (Dyed cloth, wood, etc)

	var/beacons = FALSE as num
	var/sandbags = FALSE as num

SETTER(/obj/item/stack, amount)

CAPABILITIES(/obj/item/stack)
	configure(item_handling(cavity_implantable = FALSE))
	configure(item_handling(randpixel = 7, center_x = 0, center_y = 0))
	ref_many(nameof(synths), /datum/matter_synth)
	interface("MaterialStack", state = nameof(GLOB.tgui_hands_state), input = in_hand())
	ui_shape(amount = num(), recipes = stack_recipe_tree())
	op("make", ui_act("make", arg("multiplier", num()), arg("ref", schema_ref(/datum/xform))), then(PROC_REF(ui_act_make)))
	op("consolidate", item(/obj/item/gripper), passes(), then(PROC_REF(consolidated)))
	op("combine", item(/obj/item/stack), passes(), when(req(PROC_REF(held_is_another))), then(PROC_REF(combined)))
	op("split", hand(), ungated(), label("Split"), when_proc(PROC_REF(split_askable)),
		asks(/datum/prompt/number, fields = list("title" = "Split stacks", "question" = computed(PROC_REF(split_question)), "default" = 1, "max_value" = computed(PROC_REF(split_max)), "min_value" = 1, "step" = 0.01, "ask_flags" = ASK_CARRIED | ASK_CAPABLE, "timeout" = 0), step = "amount"),
		then(PROC_REF(split_asked)))
	// A recipe takes its build time (none: at once); the stack is claimed meanwhile, and what the recipe asked for comes from produce_recipe().
	op("build", ai(), claims(CLAIM_TARGET), takes("recipe", "required", "produced"), wait(PROC_REF(build_time), keeps = TARGET_PRESENT | ALIVE | STAY), then(PROC_REF(produce_recipe_done)))
	param(nameof(amount_at_make), pos = 1)
	setup(PROC_REF(stack_start))

/// The amount a stack is made with (its constructor param): null for its own, negative for a full stack.
/obj/item/stack/var/amount_at_make as num|null

/// A stack sets its stack type, its starting amount (a negative one is a full stack), its in-hand sprite and its sale.
/obj/item/stack/proc/stack_start() as null
	if(!stacktype)
		stacktype = type
	if(!no_variants)
		item_state = initial(icon_state) // the in-hand sprite of a stack with variants is the plain one, whatever the pile shows
	var/starting_amount = amount_at_make
	if(!isnull(starting_amount)) // Could be 0
		// Negative numbers are 'give full stack', like -1
		if(starting_amount < 0)
			// But sometimes a coder forgot to define what that even means
			if(max_amount)
				starting_amount = max_amount
			else
				starting_amount = 1
		set_amount(starting_amount, TRUE)
	make_sellable(/datum/sellable/material_stack)

/obj/item/stack/get_material_composition(breakdown_flags as num)
	. = ..()
	for(var/M in .)
		.[M] *= amount

/obj/item/stack/draw(datum/look/look)
	..()
	look.state(look_state())

/// The icon state the pile shows: by how full it is (a stack with no variants keeps its own).
/obj/item/stack/proc/look_state() as text
	if(no_variants || amount <= (max_amount * (1/3)))
		return initial(icon_state)
	if(amount <= (max_amount * (2/3)))
		return "[initial(icon_state)]_2"
	return "[initial(icon_state)]_3"

/obj/item/stack/proc/get_examine_string() as text
	if(!uses_charge)
		return "There [src.amount == 1 ? "is" : "are"] [src.amount] [src.singular_name]\s in the stack."
	else
		return "There is enough charge for [get_amount()]."

/obj/item/stack/examine(mob/user)
	. = ..()

	if(Adjacent(user))
		. += get_examine_string()

/// The stack's recipe window data.
/obj/item/stack/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num) */ = list()

	data["amount"] = get_amount()

	return data

/obj/item/stack/ui_static_data(datum/act/eval/A)
	var/list/data = ..()

	data["recipes"] = recursively_build_recipes(recipes)

	return data

/// The recipe tree the window gets (recursively_build_recipes()): by title, a recipe (build_recipe()) or a group of further entries.
UI_SCHEMA(stack_recipe_tree, map_of(schema_text(), one_of(row(res_amount = num(), max_res_amount = num(), req_amount = num(), ref = num()), stack_recipe_tree())))

/obj/item/stack/proc/recursively_build_recipes(list/recipe_to_iterate /*: list(/datum/xform|/datum/xform_group) */) as /list /*returns: list(text = json|path|/datum)*/
	var/list/L = list()
	for(var/recipe in recipe_to_iterate)
		if(istype(recipe, /datum/xform_group))
			var/datum/xform_group/R = recipe
			L["[R.title]"] = recursively_build_recipes(R.recipes)
		if(istype(recipe, /datum/xform))
			var/datum/xform/R = recipe
			L["[R.title]"] = build_recipe(R)

	return L

/obj/item/stack/proc/build_recipe(datum/xform/R) as /list /*returns: list(text = null|num|text)*/
	return list(
		"res_amount" = R.result_amount,
		"max_res_amount" = R.max_made,
		"req_amount" = R.cost,
		"ref" = handle_of(R),
	)

/// The window's build button: `ref` is the recipe, `multiplier` how many batches.
/obj/item/stack/proc/ui_act_make(datum/act/op/A, multiplier as num, datum/xform/ref) as num
	var/mob/user = A.actor
	if(get_amount() < 1)
		spent(src)
		return

	var/datum/xform/R = ref
	if(!is_valid_recipe(R, recipes)) //href exploit protection
		return FALSE
	if(!multiplier || (multiplier <= 0)) //href exploit protection
		return
	produce_recipe(R, multiplier, user)
	return TRUE

/obj/item/stack/proc/is_valid_recipe(datum/xform/R, list/recipe_list /*: list(/datum/xform|/datum/xform_group) */) as num
	for(var/S in recipe_list)
		if(S == R)
			return TRUE
		if(istype(S, /datum/xform_group))
			var/datum/xform_group/L = S
			if(is_valid_recipe(R, L.recipes))
				return TRUE

	return FALSE

/obj/item/stack/proc/produce_recipe(datum/xform/recipe, quantity as num, mob/user) as null
	var/required = quantity*recipe.cost
	var/produced = min(quantity*recipe.result_amount, recipe.max_made)

	if(op_claimed(src))
		return

	if (!can_use(required))
		if (produced>1)
			to_chat(user, span_warning("You haven't got enough [src] to build \the [produced] [recipe.title]\s!"))
		else
			to_chat(user, span_warning("You haven't got enough [src] to build \the [recipe.title]!"))
		return

	if (recipe.one_per_turf && (locate_within(user.loc, recipe.result)))
		to_chat(user, span_warning("There is another [recipe.title] here!"))
		return

	if (recipe.on_floor && !isfloor(user.loc))
		to_chat(user, span_warning("\The [recipe.title] must be constructed on the floor!"))
		return

	if (recipe.build_time)
		to_chat(user, span_notice("Building [recipe.title] ..."))
	start_build(user, recipe, required, produced)

/// Set to log what every fabricator print and stack recipe records against what it cost (FAB: lines in the world log).
GLOBAL_VAR_INIT(fab_trace, FALSE) //: num|null

/// A material list as text for the FAB trace: name amount, scaled.
/proc/fab_matter_text(list/matter /*: list(/datum/material = num) */, scale as num) as text
	var/list/parts /*: list(text) */ = list()
	for(var/key in matter)
		var/datum/material/material = istype(key, /datum/material) ? key : get_material_by_name(key)
		parts += "[istype(material) ? material.name : key] [round(matter[key] * scale)]"
	return parts.Join(", ") || "nothing"

/// Makes what `recipe` makes at `where` from `required` units of a stack, `produced` of them. The product is recorded as made of exactly what it cost, never
/// more: its matter is what the units were worth, capped at what an item of its size can hold (stack_recipe_matter()). The build and the conservation
/// sweep (code/tests/unit_tests/fab_conservation_tests.dm) both read this, so the sweep sees what a player gets.
/proc/stack_recipe_product(datum/xform/recipe, atom/where, required as num, produced as num) as /atom
	var/atom/O
	if(recipe.use_material)
		// a stack that is not a material sheet takes its amount as the constructor's first argument, not a material
		if(ispath(recipe.result, /obj/item/stack) && !ispath(recipe.result, /obj/item/stack/material))
			O = new recipe.result(where)
		else
			O = new recipe.result(where, recipe.use_material)
		if(isitem(O))
			stack_recipe_matter(O, recipe.use_material, required, produced)
	else
		O = variant_new(recipe.result, where) // a path, or a VARIANT() reference
		if(recipe.matter_material && isitem(O))
			stack_recipe_matter(O, recipe.matter_material, required, produced)
	return O

/// Law of equivalent exchange: the product is made of what it cost, at most what its size can hold.
/proc/stack_recipe_matter(obj/item/product, material_id as text, required as num, produced as num) as null
	var/mattermult = min(SHEET_MATERIAL_AMOUNT, 400 * product.w_class)
	product.set_single_material(material_id, mattermult / produced * required)
	if(GLOB.fab_trace)
		log_world("FAB: stack recipe made [product] of [required] units: recorded [round(mattermult / produced * required)] of [material_id] across [produced] made")

/// Starts the build op: the recipe, what it costs and what it makes ride with the call.
/obj/item/stack/proc/start_build(mob/user, datum/xform/recipe, required as num, produced as num) as null
	perform_op(user, src, "build", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("recipe" = recipe, "required" = required, "produced" = produced))

/obj/item/stack/proc/build_time(datum/act/op/A) as num
	var/datum/xform/recipe = A.arg("recipe")
	return recipe.build_time

/// The build time is over: spend the stack and make the thing.
/obj/item/stack/proc/produce_recipe_done(datum/act/op/A) as num
	var/datum/xform/recipe = A.arg("recipe")
	var/mob/user = A.actor
	var/required = A.arg("required")
	var/produced = A.arg("produced")
	if (use(required))
		var/atom/O = stack_recipe_product(recipe, user.loc, required, produced)

		O.set_dir(user.dir)
		O.add_fingerprint(user)
		if (istype(O, /obj/item/stack))
			var/obj/item/stack/S = O
			S.set_amount(produced, TRUE)
			S.add_to_stacks(user)
		if (isitem(O))
			var/obj/item/P = O
			P.set_persist_storable(FALSE)
		if (istype(O, /obj/item/storage)) //BubbleWrap - so newly formed boxes are empty
			for (var/obj/item/I in O)
				spent(I)

		if ((pass_color || recipe.pass_color))
			if(!color)
				if(recipe.use_material)
					var/datum/material/MAT = get_material_by_name(recipe.use_material)
					if(MAT.icon_colour)
						O.set_color(MAT.icon_colour)
				else
					return OP_OK
			else
				O.set_color(color)
		return OP_OK
	return OP_FAILED

//Return 1 if an immediate subsequent call to use() would succeed.
//Ensures that code dealing with stacks uses the same logic
/obj/item/stack/proc/can_use(used as num) as num
	if(used < 0 || (used != round(used)))
		stack_trace("Tried to use a bad stack amount: [used]. Location: [src.loc] ([src.x],[src.y],[src.z])")
		return 0
	if(get_amount() < used)
		return 0
	return 1

/obj/item/stack/proc/use(used as num) as num
	if(!can_use(used))
		return 0
	if(!uses_charge)
		set_amount(amount - used, TRUE)
		if (amount <= 0)
			// Tell container that we used up a stack
			if(istype( loc, /obj/item/storage))
				var/obj/item/storage/holder = loc
				holder.remove_from_storage( src, null)
			spent(src) //should be safe to qdel immediately since if someone is still using this stack it will persist for a little while longer
		return 1
	else
		if(get_amount() < used)
			return 0
		for(var/i = 1 to uses_charge)
			var/datum/matter_synth/S = synths[i]
			S.use_charge(charge_costs[i] * used) // Doesn't need to be deleted
		return 1

/obj/item/stack/proc/add(extra as num) as num
	if(extra < 0 || (extra != round(extra)))
		stack_trace("Tried to add a bad stack amount: [extra]. Location: [src.loc] ([src.x],[src.y],[src.z])")
		return 0
	if(!uses_charge)
		if(amount + extra > get_max_amount())
			return 0
		else
			set_amount(amount + extra, TRUE)
		return 1
	else if(!synths || synths.len < uses_charge)
		return 0
	else
		for(var/i = 1 to uses_charge)
			var/datum/matter_synth/S = synths[i]
			S.add_charge(charge_costs[i] * extra)

/obj/item/stack/proc/set_amount(new_amount as num, no_limits = FALSE as num) as num
	if(new_amount < 0 || (new_amount != round(new_amount)))
		stack_trace("Tried to set a bad stack amount: [new_amount]. Location: [src.loc] ([src.x],[src.y],[src.z])")
		return 0

	// Clean up the new amount
	new_amount = max(round(new_amount), 0)

	// Can exceed max if you really want
	if(new_amount > max_amount && !no_limits)
		new_amount = max_amount

	if(amount != new_amount)
		amount = new_amount
		tracked_changed(src, nameof(amount))

	// Can set it to 0 without qdel if you really want
	if(amount == 0 && !no_limits)
		spent(src)
		return FALSE

	return TRUE

/*
	The transfer and split procs work differently than use() and add().
	Whereas those procs take no action if the desired amount cannot be added or removed these procs will try to transfer whatever they can.
	They also remove an equal amount from the source stack.
*/

//attempts to transfer amount to S, and returns the amount actually transferred
/obj/item/stack/proc/transfer_to(obj/item/stack/S, tamount=null as num, type_verified as num) as num
	if (!get_amount())
		return 0
	if ((stacktype != S.stacktype) && !type_verified)
		return 0
	if ((strict_color_stacking || S.strict_color_stacking) && S.color != color)
		return 0

	if (isnull(tamount))
		tamount = src.get_amount()

	if(tamount < 0 || (tamount != round(tamount)))
		stack_trace("Tried to transfer a bad stack amount: [tamount]. Location: [src.loc] ([src.x],[src.y],[src.z])")
		return 0

	var/transfer = max(min(tamount, src.get_amount(), (S.get_max_amount() - S.get_amount())), 0)

	var/orig_amount = src.get_amount()
	if (transfer && src.use(transfer))
		S.add(transfer)
		if (prob(transfer/orig_amount * 100))
			transfer_fingerprints_to(S)
			transfer_blooddna_to(S)
		return transfer
	return 0

//creates a new stack with the specified amount; detached = TRUE leaves it in nullspace, for a caller that places it itself (slot_split)
/obj/item/stack/proc/split(tamount as num|text, detached = FALSE as num) as /obj/item/stack
	if (!amount)
		return null
	if(uses_charge)
		return null

	if(tamount < 0 || (tamount != round(tamount)))
		stack_trace("Tried to split a bad stack amount: [tamount]")
		return null

	var/transfer = max(min(tamount, src.amount, initial(max_amount)), 0)

	var/orig_amount = src.amount
	if (transfer && src.use(transfer))
		var/obj/item/stack/newstack = new src.type(detached ? null : loc, transfer)
		newstack.set_color(color)
		copy_stack_properties(newstack)
		if (prob(transfer/orig_amount * 100))
			transfer_fingerprints_to(newstack)
			transfer_blooddna_to(newstack)
		return newstack
	return null

/// A stack is a quantity: the units it carries are its amount (a slot declared quantity = TRUE costs it by them).
/obj/item/stack/slot_units()
	return get_amount()

/// A part of this stack, not yet anywhere, for a partial insert; this one keeps the rest. Null for a charge-fed stack.
/obj/item/stack/slot_split(units as num|text)
	return split(units, TRUE)

/// A part that did not land goes back into this stack.
/obj/item/stack/slot_unsplit(obj/item/stack/part)
	if(!istype(part) || QDELETED(part))
		return FALSE
	part.merge(src)
	return TRUE

/// Called by split() on the freshly constructed stack so subtypes whose identity
/// is per-instance state (a runtime material, a feedstock lot) rather than the
/// type path can carry it across. `new src.type(...)` alone only copies the type.
/obj/item/stack/proc/copy_stack_properties(obj/item/stack/newstack) as null
	return

/obj/item/stack/proc/get_amount() as num
	if(uses_charge)
		if(!synths || synths.len < uses_charge)
			return 0
		var/datum/matter_synth/S = synths[1]
		. = round(S.get_charge() / charge_costs[1])
		if(uses_charge > 1)
			for(var/i = 2 to uses_charge)
				S = synths[i]
				. = min(., round(S.get_charge() / charge_costs[i]))
		return
	return amount

/obj/item/stack/proc/get_max_amount() as num
	if(uses_charge)
		if(!synths || synths.len < uses_charge)
			return 0
		var/datum/matter_synth/S = synths[1]
		. = round(S.max_energy / charge_costs[1])
		if(uses_charge > 1)
			for(var/i = 2 to uses_charge)
				S = synths[i]
				. = min(., round(S.max_energy / charge_costs[i]))
		return
	return max_amount

/obj/item/stack/proc/add_to_stacks(mob/user as mob) as null
	for (var/obj/item/stack/item in user.loc)
		if (item==src)
			continue
		var/transfer = src.transfer_to(item)
		if (transfer)
			to_chat(user, span_notice("You add a new [item.singular_name] to the stack. It now contains [item.amount] [item.singular_name]\s."))
		if(!amount)
			break

/// Touching the stack in the other hand asks how many to split off; otherwise the touch goes on to the pickup.
/obj/item/stack/proc/split_askable(datum/act/op/A) as num
	return A.actor.get_inactive_hand() == src

/obj/item/stack/proc/split_question(datum/act/op/A) as text
	return "How many stacks of [src] would you like to split off?  There are currently [amount]."

/obj/item/stack/proc/split_max(datum/act/op/A) as num
	return amount

/// The answered count is split off into the hands.
/obj/item/stack/proc/split_asked(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/request/answer = A.answer
	if(!answer)
		return OP_OK
	var/N = answer.value
	if(N != round(N))
		to_chat(user, span_warning("You cannot separate a non-whole number of stacks!"))
		return OP_OK
	if(N)
		var/obj/item/stack/F = src.split(N)
		if (F)
			user.put_in_hands(F)
			src.add_fingerprint(user)
			F.add_fingerprint(user)
			if (!QDELETED(src) && user.check_current_machine(src))
				src.interact(user)
	return OP_OK

/// A cyborg's gripper gathers the stacks around it into this one.
/obj/item/stack/proc/consolidated(datum/act/op/A) as num
	var/obj/item/gripper/G = A.held
	G.consolidate_stacks(src)
	return OP_OK

/// A stack clicked with itself in the hand is the in-hand use, not a stack held against another.
/obj/item/stack/proc/held_is_another(datum/act/op/A) /*returns: path*/
	return (A.held != src) ? null : /datum/msg/req_failed

/// A stack held against this one: this one pours into it.
/obj/item/stack/proc/combined(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/stack/S = A.held
	src.transfer_to(S)
	if(QDELETED(src))
		return OP_OK

	if (S && user.check_current_machine(S))
		S.interact(user)
	if (src && user.check_current_machine(src))
		src.interact(user)
	return OP_OK

/// Pours this stack into the other partial stacks of its kind on its turf, until it is used up or they are full. transfer_to() checks the
/// stacktype and colour and caps on get_max_amount() before it takes anything, so nothing is used that the other stack cannot hold (the old
/// version took the amount with use() and then add() refused it past get_max_amount(), which lost the stack).
/obj/item/stack/proc/combine_in_loc() as null
	if(!isturf(loc) || uses_charge || QDELETED(src))
		return
	FOR_CONTENTS(var/obj/item/stack/S, loc)
		if(QDELETED(src) || amount < 1)
			return
		if(S == src || QDELETED(S) || S.uses_charge || S.stacktype != stacktype)
			continue
		if(S.get_amount() >= S.get_max_amount())
			continue
		transfer_to(S)

/obj/item/stack/dropped(mob/user, equipping as num, slot as text)
	. = ..()
	if(isturf(loc))
		combine_in_loc()

/obj/item/stack/Moved(atom/old_loc, direction as num, forced as num)
	. = ..()
	var/atom/movable/pulledby = src?.pulled_by_mob()
	if(pulledby && isturf(loc))
		combine_in_loc()

/obj/item/stack/proc/reagents_per_sheet() as num
	return REAGENTS_PER_SHEET // units total of reagents when grinded

// Porting stack dragging/auto stacking from TG.

/obj/item/stack/proc/merge(obj/item/stack/S) as null //Merge src into S, as much as possible
	var/transfer = get_amount()
	transfer = min(transfer, S.max_amount - S.amount)
	var/atom/movable/pulledby2 = src?.pulled_by_mob()
	if(ismob(pulledby2))
		var/mob/dragging = pulledby2
		dragging.start_pulling(S)
	transfer_fingerprints_to(S)
	S.init_forensic_data().merge_blooddna(forensic_data)
	use(transfer)
	S.add(transfer)

/obj/item/stack/proc/can_merge(obj/item/stack/S) as num
	if(uses_charge || S.uses_charge) // This should realistically never happen, but in case it does lets avoid breaking things.
		return
	if(S.stacktype != stacktype)
		return
	if(S.amount >= S.max_amount)
		return
	if(!isturf(loc) || !isturf(S.loc))
		return FALSE
	if(src == S)
		return FALSE
	if(ismob(S.loc) || ismob(loc))
		return FALSE
	if(S.throwing || throwing)
		return FALSE
	if(S.amount < 1 || amount < 1)
		return FALSE
	return TRUE

/obj/item/stack/Crossed(atom/movable/AM)
	if(istype(AM, src.type)) // Sanity so we don't try to merge non-stacks.
		if(can_merge(AM))
			merge(AM)
	return ..()



/obj/item/stack/proc/set_uses_charge(value as num) as num
	if(uses_charge == value)
		return FALSE
	uses_charge = value
	tracked_changed(src, nameof(uses_charge))
	return TRUE
SETTER(/obj/item/stack, uses_charge)
/obj/item/stack/proc/set_charge_costs(list/value /*: list(num) */) as num
	if(charge_costs == value)
		return FALSE
	charge_costs = value ? value.Copy() : null
	tracked_changed(src, nameof(charge_costs))
	return TRUE
SETTER(/obj/item/stack, charge_costs)
/obj/item/stack/proc/amount_read_keys() as /list /*returns: list(list(/datum/matter_synth|text)|list(/obj/item/stack|text))*/
	. = list(list(src, nameof(amount)), list(src, nameof(uses_charge)), list(src, nameof(charge_costs)), list(src, nameof(synths)))
	for(var/datum/matter_synth/S as anything in synths)
		. += list(list(S, nameof(S.energy)))

/// Model mutation keeps charged units coherent.
/obj/item/stack/proc/add_synth(datum/matter_synth/S) as /datum
	return rel_add(src, nameof(synths), S)

