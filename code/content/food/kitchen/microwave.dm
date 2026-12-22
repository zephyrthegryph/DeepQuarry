/// Returned by cook_loop() when the loop is over.
#define MICROWAVE_LOOP_STOP "__loop_stop"

#define MICROWAVE_FLAGS (OPENCONTAINER | NOREACT)
#define MICROWAVE_NORMAL 0
#define MICROWAVE_MUCK 1
#define MICROWAVE_PRE 2

#define NOT_BROKEN 0
#define KINDA_BROKEN 1
#define REALLY_BROKEN 2

#define MAX_MICROWAVE_DIRTINESS 100

/obj/machinery/microwave
	name = "microwave"
	desc = "Studies are inconclusive on whether pressing your face against the glass is harmful."
	icon = 'icons/obj/kitchen.dmi'
	icon_state = "mw"
	layer = 2.9
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	flags = MICROWAVE_FLAGS
	var/operating = FALSE as num
	var/dirty = 0 as num // = {0..100} Does it need cleaning?
	var/broken = NOT_BROKEN as num // ={0,1,2} How broken is it???
	var/advanced_microwave = FALSE as num // is this an advanced microwave?
	var/always_advanced = FALSE as num // is this advanced no matter what?
	var/efficiency = 0 as num
	/// The running cook loop (begin_cook_loop()): MICROWAVE_NORMAL/PRE/MUCK, cycles left, delay.
	var/loop_type = MICROWAVE_NORMAL as num
	var/loop_cycles = 0 as num
	var/loop_wait = 1 SECOND as num

	/// Columns and rows of its ingredient grid (RefreshParts() sizes them from its matter bins).
	var/grid_w = 10 as num
	var/grid_h = 2 as num
	var/appliancetype = MICROWAVE as num
	var/datum/looping_sound/microwave/soundloop

	var/visible_action = "turns on" as text
	var/audible_action = null as text|null

MSG_DEF_SELF(microwave/running, "it is running")
MSG_DEF(microwave/ejecting, span_notice("You try to open %T% and remove its contents."), span_notice("%U% tries to open %T% and remove its contents."))

CAPABILITIES(/obj/machinery/microwave)
	cell_grid(w = nameof(/obj/machinery/microwave::grid_w), h = nameof(/obj/machinery/microwave::grid_h), slot = CONTAINER_SLOT_MICROWAVE)
	slot(CONTAINER_SLOT_MICROWAVE, fits = part_make(/datum/entry/part/req/storage/cells))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/microwave, maintenance_flags = MACHINE_MAINT_PANEL | MACHINE_MAINT_FRAME))
	configure(movable_motion(unacidable = TRUE))
	configure(machine_usage(interface_sound = SFX_BUTTON, click_volume = 30))
	default_parts()
	configure(uses_power(idle = 5, active = 2000))
	reagents(100)
	owns_one(nameof(soundloop), /datum/looping_sound/microwave, starts = /datum/looping_sound/microwave)
	every(PROC_REF(loop_delay), then(PROC_REF(cook_loop_step)), when = nameof(loop_running))
	interface("Microwave")
	ui_shape(broken = int(), operating = bool(), dirty = bool(), items = list_of(row(name = schema_text(), amt = int(), extra = schema_text(), icon = row(icon = schema_text(), icon_state = schema_text()))), reagents = list_of(row(name = schema_text(), amt = num(), extra = schema_text(), color = schema_text())), recipe = nullable(schema_text()), recipe_name = nullable(schema_text()))
	without("ui_open")
	op("cook", ui_act("cook"), needs(req_is(nameof(operating), FALSE, because = MSG(microwave/running))), then(PROC_REF(ui_act_cook)))
	op("dispose", ui_act("dispose"), needs(req_is(nameof(operating), FALSE, because = MSG(microwave/running))), then(PROC_REF(ui_act_dispose)))
	op("use_crowbar", tool(TOOL_CROWBAR), priority(OP_PRIORITY_DEFAULT), when(not(nameof(panel_open))), begins(PROC_REF(secure_begins)), wait(PROC_REF(secure_time)), on_interrupt(PROC_REF(secure_interrupted)), then(PROC_REF(secure_done)))
	op("clean", item(/obj/item), priority(OP_PRIORITY_DEFAULT), label("Clean"), when(req(PROC_REF(can_clean))), begins(MSG(microwave/clean_begins)), wait(2 SECONDS), then(PROC_REF(clean_done)))
	op("use_wrench", tool(TOOL_WRENCH), priority(OP_PRIORITY_DEFAULT), label("Fix"), when_proc(PROC_REF(kinda_broken)), starts(PROC_REF(repair_started)), begins(PROC_REF(repair_begins)), wait(2 SECONDS), then(PROC_REF(fully_repaired)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), label("Fix"), when_proc(PROC_REF(really_broken)), starts(PROC_REF(repair_started)), begins(PROC_REF(repair_begins)), wait(2 SECONDS), then(PROC_REF(partly_repaired)))
	op("microwave_interaction_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(microwave_interaction_item)))
	op("microwave_interaction_eject_pai", hand(), ungated(), stance(I_GRAB), priority(OP_PRIORITY_DEFAULT - 1), label("Eject pAI"), then(PROC_REF(microwave_interaction_eject_pai)))
	op("microwave_interaction_hand", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 2), label("Use"), then(PROC_REF(microwave_interaction_hand)))
	op("microwave_verb_eject", inputs(hand(), menu()), ungated(), answers(INTENT_EJECT), label("Eject content"), needs(req_adjacent(), req_capable()), begins(MSG(microwave/ejecting)), wait(1 SECOND), then(PROC_REF(eject_done)))

/obj/machinery/microwave/advanced
	name = "deluxe microwave"
	icon = 'icons/obj/deluxemicrowave.dmi'
	always_advanced = TRUE
	advanced_microwave = TRUE

//see code/modules/food/recipes_microwave.dm for recipes

/*******************
*   Initialising
********************/

/obj/machinery/microwave/RefreshParts()
	var/smrating = get_part_rating(/obj/item/stock_parts/scanning_module)
	var/mbrating = get_part_rating(/obj/item/stock_parts/matter_bin)
	var/mlrating = get_part_rating(/obj/item/stock_parts/micro_laser)
	var/caprating = get_part_rating(/obj/item/stock_parts/capacitor)

	// If it's advanced
	if(smrating >= 3 || always_advanced)
		advanced_microwave = TRUE
		name = "deluxe microwave"
		set_icon('icons/obj/deluxemicrowave.dmi')
	else
		advanced_microwave = FALSE
		name = "microwave"
		set_icon('icons/obj/kitchen.dmi')

	// Upgrade the microwave based on the ratings of its components
	// What the old item count allowed ((40 or 10) per bin rating) is the number of cells, ten to a row, as many rows as the grid can have.
	var/cells = max(1, (advanced_microwave ? 40 : 10) * mbrating)
	set_grid_w(min(cells, 10))
	set_grid_h(min(CEILING(cells / grid_w, 1), CELL_GRID_MAX_H))
	reagents.maximum_volume = (advanced_microwave ? 200 : 40) * mbrating
	efficiency = mlrating
	set_active_power_usage(max(100, 2000 / caprating))


// its contents are disposed and a pAI inside is ejected.
/obj/machinery/microwave/on_destroy(force as num)
	dispose(FALSE)
	if(paicard)
		ejectpai()
	..()

/*******************
*   Item Adding
********************/

/// Appearance reader: broken, bloody or clean.
/obj/machinery/microwave/proc/appearance_mw_condition() as text
	if(broken)
		return "b"
	if(dirty >= MAX_MICROWAVE_DIRTINESS)
		return "bloody"
	return "clean"

/// The look (the draw sweep: from its template and its layers).
/obj/machinery/microwave/draw(datum/look/look)
	..()
	look.state("mw[operating ? "1" : ""]")
	switch("[appearance_mw_condition()]")
		if("b")
			look.state("mwb")
		if("bloody")
			look.state("mwbloody0")
	if(appearance_mw_bloody_operating() == 1)
		look.state("mwbloody1")

// The cooking pot keeps its own procedural icon override (fantasy_items.dm) that never calls the parent.

/// Appearance reader: bloody (not broken) and running.
/obj/machinery/microwave/proc/appearance_mw_bloody_operating() as num
	return !broken && dirty >= MAX_MICROWAVE_DIRTINESS && operating ? 1 : 0


/obj/machinery/microwave/proc/post_state_change() as null
	update_static_data_for_all_viewers()
	SStgui.update_uis(src)

/// Old attackby.
/obj/machinery/microwave/proc/microwave_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	if(handle_broken(O, user)) return OP_OK
	if(handle_dirty(O, user)) return OP_OK
	if(default_part_replacement(user, O)) return OP_OK
	if(try_insert_item(O, user)) return OP_OK
	if(try_insert_reagent(O, user)) return OP_PASS // the container's afterattack pours
	if(istype(O,/obj/item/grab))
		var/obj/item/grab/G = O
		to_chat(user, span_warning("Unfortunately, the laws of physics prevent you from inserting \the [G?.grab_target()] into \the [src]."))
		return OP_OK
	if(istype(O, /obj/item/paicard))
		if(!paicard)
			insertpai(user, O)
			return OP_OK
		to_chat(user, span_warning("There is already a pAI inserted, and you don't feel like cooking \the [O]."))
		return OP_OK
	if(istype(O, /obj/item/gripper)) //Grippers count as 'attacking' before the thing they're holding. Don't send a message.
		return OP_PASS
	to_chat(user, span_warning("You have no idea what you can cook with \the [O]."))
	post_state_change()
	return OP_DECLINE

/obj/machinery/microwave/proc/handle_broken(obj/item/O, mob/user) as num
	if(src.broken <= NOT_BROKEN)
		return FALSE

	to_chat(user, span_warning("It's broken!"))
	return TRUE

/// The screwdriver fixes a really broken microwave halfway, the wrench a half-broken one fully.
/obj/machinery/microwave/proc/really_broken(datum/act/op/A) as num
	return read_once(broken) == REALLY_BROKEN

/obj/machinery/microwave/proc/kinda_broken(datum/act/op/A) as num
	return read_once(broken) == KINDA_BROKEN

/obj/machinery/microwave/proc/repair_started(datum/act/op/A) as null
	playsound(src, sounds_of(A.held).use, 50, TRUE)

/obj/machinery/microwave/proc/repair_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start to fix part of \the [src].", "\The [A.actor] starts to fix part of \the [src].")

/obj/machinery/microwave/proc/partly_repaired(datum/act/op/A) as num
	do_repair_step_tool_done(A.actor, FALSE)
	return OP_OK

/obj/machinery/microwave/proc/fully_repaired(datum/act/op/A) as num
	do_repair_step_tool_done(A.actor, TRUE)
	return OP_OK

/obj/machinery/microwave/proc/do_repair_step_tool_done(mob/user, full_repair as num) as num

	act_message(user, src, MSG_SELF(span_notice(full_repair ? "You have fixed %T%." : "You have fixed part of %T%.")), \
		MSG_OTHERS(span_infoplain(span_bold("%U%") + (full_repair ? " fixes %T%." : " fixes part of %T%."))))

	set_broken(full_repair ? NOT_BROKEN : KINDA_BROKEN)
	flags |= MICROWAVE_FLAGS

	post_state_change()
	return TRUE

/obj/machinery/microwave/proc/handle_dirty(obj/item/O, mob/user) as num
	if(dirty < MAX_MICROWAVE_DIRTINESS)
		return FALSE

	if(!is_type_in_list(O, list(/obj/item/soap, /obj/item/reagent_containers/spray, /obj/item/reagent_containers/glass/rag)))
		to_chat(user, span_warning("It's dirty!"))
		return TRUE

	return TRUE

MSG_DEF(microwave/clean_begins, span_notice("You start to clean %T%."), span_infoplain(span_bold("%U%") + " starts to clean %T%."))

/// Requirement: a full dirty, unbroken microwave and a cleaner in hand (anything else falls through to handle_dirty()'s refusal).
/obj/machinery/microwave/proc/can_clean(datum/act/op/A) /*returns: path*/
	return (dirty >= MAX_MICROWAVE_DIRTINESS && broken <= NOT_BROKEN && is_type_in_list(A.held, list(/obj/item/soap, /obj/item/reagent_containers/spray, /obj/item/reagent_containers/glass/rag))) ? null : /datum/msg/req_failed

/obj/machinery/microwave/proc/clean_done(datum/act/op/A) as num
	act_message(A.actor, src, MSG_SELF(span_notice("You have cleaned %T%.")), MSG_OTHERS(span_infoplain(span_bold("%U%") + " has cleaned %T%.")))

	set_dirty(0)
	flags |= MICROWAVE_FLAGS
	post_state_change()
	return OP_OK

/// Whether the ingredient grid has a free rectangle for `thing`.
/obj/machinery/microwave/proc/has_room_for(atom/movable/thing) as num
	return !!cell_grid_of(src)?.room_for(src, thing)

/// Old attackby ingredient loading: a kitchen ingredient (one of a stack) or a bag of plants goes into the ingredient grid, or is refused for want of room.
/obj/machinery/microwave/proc/try_insert_item(obj/item/O, mob/user) as num
	if(is_type_in_list(O, kitchen_acceptable_items()))
		if(!has_room_for(O))
			to_chat(user, span_warning("\The [src] is full of ingredients, you cannot put more."))
			return TRUE
		var/obj/item/stack/our_stack = O
		if(istype(our_stack) && our_stack.get_amount() > 0)
			var/obj/item/stack/St = our_stack.split(1)
			if(!move_into(src, CONTAINER_SLOT_MICROWAVE, St, user))
				St.merge(our_stack) // it did not go in: the one taken off goes back on the stack
				return TRUE
			act_message(user, src, MSG_SELF(span_notice("You add one [O] to %T%.")), MSG_OTHERS(span_notice(span_bold("%U%") + " has added one [O] to %T%.")))
			return TRUE
		if(!move_into(src, CONTAINER_SLOT_MICROWAVE, O, user))
			return TRUE
		act_message(user, src, MSG_SELF(span_notice("You add %I% to %T%.")), MSG_OTHERS(span_infoplain(span_bold("%U%") + " has added %I% to %T%.")), item = O)
		return TRUE
	if(istype(O, /obj/item/storage/bag/plants)) // There might be a better way about making plant bags dump their contents into a microwave, but it works.
		var/failed = 1
		for(var/obj/item/G in contents_of(O))
			if(!G.reagents || !G.reagents.total_volume)
				continue
			failed = 0
			if(!has_room_for(G))
				to_chat(user, span_warning("\The [src] is full of ingredients, you cannot put more."))
				return TRUE
			move_into(src, CONTAINER_SLOT_MICROWAVE, G, user)

		if(failed)
			to_chat(user, "Nothing in \the [O] can be used for cooking.")
			return TRUE

		to_chat(user, !length(O.contents) ? "You empty \the [O] into \the [src]." : "You fill \the [src] from \the [O].")
		return TRUE
	return FALSE

/obj/machinery/microwave/proc/try_insert_reagent(obj/item/O, mob/user) as num
	if(is_type_in_list(O, list(/obj/item/reagent_containers/glass, /obj/item/reagent_containers/food/drinks, /obj/item/reagent_containers/food/condiment)))
		if (!O.reagents)
			to_chat(user, span_warning("\The [O] is empty!"))
			return TRUE
		for (var/datum/reagent/R in O.reagents.reagent_list)
			if (!(R.id in kitchen_acceptable_reagents()))
				to_chat(user, span_warning("\The [O] contains components unsuitable for cooking."))
				return TRUE
		// gotta let afterattack resolve
		after(src, 1 SECOND, TYPE_PROC_REF(/datum, update_static_data_for_all_viewers))
		return TRUE
	return FALSE

/// How long securing or unsecuring takes: two seconds, shorter with a faster crowbar.
/obj/machinery/microwave/proc/secure_time(datum/act/op/A) as num
	var/obj/item/tool = A.held
	return (2 SECONDS) / tooling_of(tool).speed

/obj/machinery/microwave/proc/secure_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text(span_notice("You attempt to [anchored ? "unsecure" : "secure"] %T%."), span_notice("%U% begins [anchored ? "unsecuring" : "securing"] %T%."))

/obj/machinery/microwave/proc/secure_interrupted(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You decide not to do that."))

/obj/machinery/microwave/proc/secure_done(datum/act/op/A) as num
	act_message(A.actor, src, MSG_SELF(span_notice("You [anchored ? "unsecure" : "secure"] %T%.")), \
		MSG_OTHERS(span_notice("%U% [anchored ? "unsecures" : "secures"] %T%.")))
	set_anchored(!anchored)
	return OP_OK

/obj/machinery/microwave/tgui_status(mob/user)
	if(user == paicard?.pai)
		return STATUS_INTERACTIVE
	. = ..()

/// Old attack_hand with Grab held: pull the pAI out. Without one, the ordinary touch.
/obj/machinery/microwave/proc/microwave_interaction_eject_pai(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!paicard)
		return OP_DECLINE
	ejectpai(user)
	return OP_OK

/// Old attack_hand.
/obj/machinery/microwave/proc/microwave_interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	tgui_interact(user)
	return OP_OK

/*******************
*   Microwave Menu
********************/

/obj/machinery/microwave/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/spritesheet_batched/kitchen_recipes),
		get_asset_datum(/datum/asset/simple/microwave)
	)

/obj/machinery/microwave/ui_static_data(datum/act/eval/A)
	var/list/data = ..()

	var/datum/xform/recipe = cooking_select(appliancetype, src)
	data["recipe"] = recipe ? sanitize_css_class_name("[recipe.rule_type]") : null
	data["recipe_name"] = recipe ? initial(recipe.result:name) : null

	return data

/obj/machinery/microwave/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["broken"] = broken
	data["operating"] = operating
	var/list/merged_1 = ui_data_obj_machinery_microwave(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/microwave's window data.
/obj/machinery/microwave/proc/ui_data_obj_machinery_microwave(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	var/list/data = list()

	data["dirty"] = dirty == MAX_MICROWAVE_DIRTINESS
	data["items"] = get_items_list()

	var/list/reagents_data = list()
	for(var/datum/reagent/R in reagents.reagent_list)
		var/display_name = R.name
		if(R.id == REAGENT_ID_CAPSAICIN)
			display_name = "Hotsauce"
		if(R.id == REAGENT_ID_FROSTOIL)
			display_name = "Coldsauce"
		UNTYPED_LIST_ADD(reagents_data, list(
			"name" = display_name,
			"amt" = R.volume,
			"extra" = "unit[R.volume > 1 ? "s" : ""]",
			"color" = R.color,
		))
	data["reagents"] = reagents_data

	return data

/obj/machinery/microwave/proc/get_items_list() as /list /*returns: list(text = json|/icon|/file)*/
	var/list/data = list()

	var/list/item_count = list()
	var/list/icons /*: list(text = list(text = /icon|text)) */ = list()

	for(var/obj/ingredient in cookingContents())
		item_count[ingredient.name]++
		if(!icons[ingredient.name])
			icons[ingredient.name] = list("icon" = ingredient.icon, "icon_state" = ingredient.icon_state)

	for(var/item in item_count)
		var/display_name = item
		var/plural_name = display_name + plural_s(src, display_name)
		var/ingredient_amt = item_count[item]
		data.Add(list(list(
			"name" = capitalize(display_name),
			"amt" = ingredient_amt,
			"extra" = ingredient_amt == 1 ? display_name : plural_name,
			"icon" = icons[item],
		)))

	return data

/obj/machinery/microwave/proc/ui_act_cook(datum/act/op/A) as num
	cook()
	return TRUE

/obj/machinery/microwave/proc/ui_act_dispose(datum/act/op/A) as num
	var/mob/user = A.actor
	dispose(user = user)
	return TRUE

/***********************************
*   Microwave Menu Handling/Cooking
************************************/

/obj/machinery/microwave/proc/cook() as null
	if(!operable())
		return

	if(operating || broken > NOT_BROKEN || panel_open || !anchored || dirty >= MAX_MICROWAVE_DIRTINESS)
		return

	if(prob(max((5 / efficiency) - 5, dirty * 5)))
		muck()
		return

	if(prob(min(dirty * 5, 100)))
		start_can_fail()

	start()

/// A cook loop is running: cook_loop() every loop_wait until its cycles run out.
/obj/machinery/microwave/var/loop_running = FALSE as num

/// The cook loop's cadence.
/obj/machinery/microwave/proc/loop_delay(datum/act/A) as num
	return loop_wait

/// One scheduled cook-loop cycle.
/obj/machinery/microwave/proc/cook_loop_step(datum/act/timer/A) as null
	cook_loop()

/obj/machinery/microwave/proc/start() as null
	wzhzhzh()
	begin_cook_loop()

/obj/machinery/microwave/proc/start_can_fail() as null
	wzhzhzh()
	begin_cook_loop(MICROWAVE_PRE, 4)

/obj/machinery/microwave/proc/muck() as null
	wzhzhzh()
	play_sfx(src, SFX_EFFECTS_SPLAT) // Play a splat sound
	set_dirty(MAX_MICROWAVE_DIRTINESS) // Make it dirty so it can't be used util cleaned
	post_state_change()
	begin_cook_loop(MICROWAVE_MUCK, 4)

/// Starts (or restarts) the cook loop: the first cook_loop() runs now, the rest every loop_wait.
/obj/machinery/microwave/proc/begin_cook_loop(type = MICROWAVE_NORMAL as num, cycles = 10 as num) as null
	loop_type = type
	loop_cycles = cycles
	loop_wait = max(12 - 2 * efficiency, 2)
	if(cook_loop() != MICROWAVE_LOOP_STOP)
		set_loop_running(TRUE)

/// One cook-loop cycle (every() while loop_running).
/obj/machinery/microwave/proc/cook_loop() as text
	if((broken_now()) && loop_type == MICROWAVE_PRE)
		set_loop_running(FALSE)
		broke()
		return MICROWAVE_LOOP_STOP

	if(loop_cycles <= 0 || !length(cookingContents()))
		switch(loop_type)
			if(MICROWAVE_NORMAL)
				set_loop_running(FALSE)
				loop_finish() // may muck(), which begins a new loop
			if(MICROWAVE_MUCK)
				set_loop_running(FALSE)
				muck_finish()
				stop(FALSE)
			if(MICROWAVE_PRE)
				begin_cook_loop(MICROWAVE_NORMAL, 10)
				return
		return MICROWAVE_LOOP_STOP

	loop_cycles--

/obj/machinery/microwave/power_change()
	. = ..()
	if((power_lost()) && operating)
		broke()
		dispose(FALSE)

/obj/machinery/microwave/proc/loop_finish() as null
	var/datum/xform/recipe = cooking_select(appliancetype, src)
	if(!recipe)
		if(length(cookingContents()) >= 1)
			set_dirty(dirty + 1)
			var/obj/item/cooked = fail()
			cooked.forceMove(loc)
			if(prob(max(10,dirty*5)))
				muck()
			if(has_extra_item())
				broke()
		stop()
		return

	var/result = recipe.result
	var/valid = TRUE
	var/list/cooked_items = list()
	var/obj/temp = new /obj(src) //To prevent infinite loops, all results will be moved into a temporary location so they're not considered as inputs for other recipes
	while(valid)
		var/list/things = list()
		var/transformation/kitchen/cooking = recipe.owner_of()
		things.Add(cooking.make_food(src))
		cooked_items += things
		//Move cooked things to the buffer so they're not considered as ingredients
		for(var/atom/movable/AM in things)
			AM.forceMove(temp)

		valid = FALSE
		cooking.after_cook(src)
		recipe = cooking_select(appliancetype, src)
		if(recipe && recipe.result == result)
			valid = TRUE

	for(var/atom/movable/R as anything in cooked_items)
		move_into(src, CONTAINER_SLOT_MICROWAVE, R, force = TRUE) //Move everything from the buffer back to the container, as it always came back whatever its size

	QDEL_NULL(temp)//Delete buffer object

	//Any leftover reagents are divided amongst the foods
	var/total = reagents.total_volume
	for(var/obj/item/reagent_containers/food/snacks/S in cooked_items)
		reagents.trans_to_holder(S.reagents, total/cooked_items.len)

	for(var/obj/item/reagent_containers/food/snacks/S in cookingContents())
		S.cook()

	dispose(FALSE) //clear out anything left
	stop(TRUE)

	return

/obj/machinery/microwave/proc/wzhzhzh() as null // Whoever named this proc is fucking literally Satan. ~ Z
	visible_message(span_notice("\The [src] [visible_action]."), span_notice("You hear a [audible_action ? audible_action : "[src]"]."))
	set_operating(TRUE)
	set_use_power(USE_POWER_ACTIVE)
	post_state_change()
	soundloop.start()

/obj/machinery/microwave/proc/has_extra_item() as num //- coded to have different microwaves be able to handle different items
	var/list/basic_microwave_types = list(/obj/item/reagent_containers/food, /obj/item/grown)
	var/list/advanced_microwave_types = list(/obj/item/slime_extract, /obj/item/organ, /obj/item/stack/material)
	for (var/obj/O in cookingContents())
		if(!is_type_in_list(O, basic_microwave_types) && (!advanced_microwave || !is_type_in_list(O, advanced_microwave_types)))
			return TRUE
	return FALSE

/obj/machinery/microwave/proc/stop(success = TRUE as num) as null
	if(success)
		play_sfx(src.loc, SFX_MACHINES_DING)
	set_operating(FALSE) // Turn it off again aferwards
	if(broken)
		set_use_power(USE_POWER_OFF)
	else
		set_use_power(USE_POWER_IDLE)
	post_state_change()
	soundloop.stop()

/obj/machinery/microwave/proc/dispose(message = TRUE as num, mob/user) as null
	for (var/atom/movable/A in cookingContents())
		A.forceMove(loc)
	if (src.reagents.total_volume)
		set_dirty(dirty + 1)
	src.reagents.clear_reagents()
	if(message)
		to_chat(user, span_notice("You dispose of \the [src]'s contents."))
	SStgui.update_uis(src)

/obj/machinery/microwave/proc/muck_finish() as null
	src.visible_message(span_warning("\The [src] gets covered in muck!"))
	src.flags &= ~MICROWAVE_FLAGS //So you can't add condiments

/obj/machinery/microwave/proc/broke(spark = TRUE as num) as null
	if(spark)
		fx_sparks(src, 2)
	src.visible_message(span_warning("\The [src] breaks!")) //Let them know they're stupid
	set_broken(REALLY_BROKEN) // Make it broken so it can't be used util fixed
	src.flags &= ~MICROWAVE_FLAGS //So you can't add condiments
	src.ejectpai() // If it broke, time to yeet the PAI.

/obj/machinery/microwave/proc/fail() as /obj/item/reagent_containers/food/snacks/badrecipe
	var/obj/item/reagent_containers/food/snacks/badrecipe/ffuu = new(src)
	var/amount = 0
	for (var/obj/O in cookingContents() - ffuu)
		amount++
		if(O.reagents)
			var/id = O.reagents.get_master_reagent_id()
			if(id)
				amount+=O.reagents.get_reagent_amount(id)
		if(istype(O, /obj/item/holder))
			var/obj/item/holder/H = O
			if(H.held_mob)
				spent(H.held_mob)
		consume(O)
	src.reagents.clear_reagents()
	ffuu.reagents.add_reagent(REAGENT_ID_CARBON, amount)
	ffuu.reagents.add_reagent(REAGENT_ID_TOXIN, amount/10)
	return ffuu

/obj/machinery/microwave/proc/eject_done(datum/act/op/A) as null
	var/mob/user = A.actor
	if(operating)
		to_chat(user, span_warning("You can't do that, [src] door is locked!"))
		return

	act_message(user, src, MSG_SELF(span_notice("You have opened %T% and taken out [english_list(cookingContents())].")), \
		MSG_OTHERS(span_notice("%U% opened %T% and has taken out [english_list(cookingContents())].")))
	dispose(user = user)

/obj/machinery/microwave/CanPass(atom/movable/mover, turf/target, height=0 as num, air_group=0 as num)
	if(!mover)
		return TRUE
	if(mover.checkpass(PASSTABLE))
	//Animals can run under them, lots of empty space
		return TRUE
	return ..()

// We use this to handle cooking micros (or mice, etc) in a microwave. Janky but it works better than snowflake code to handle the same thing.
/transformation/kitchen/splat
CAPABILITIES(/transformation/kitchen/splat)
	configure(transformation(takes = list(item_term(/obj/item/holder, 1)),
		makes = list(item_term(/obj/effect/decal/cleanable/blood/gibs, 1)),
		wiki = WIKI_SPOILER))

/transformation/kitchen/splat/before_cook(obj/container)
	if(istype(container, /obj/machinery/microwave))
		var/obj/machinery/microwave/M = container
		M.muck()
		play_sfx(container.loc, SFX_ITEMS_DROP_FLESH)
	. = ..()

/transformation/kitchen/splat/make_food(obj/container)
	for(var/obj/item/holder/H in contents_of(container))
		if(H.held_mob)
			to_chat(H.held_mob, span_danger("You hear an earsplitting humming and your head aches!"), type = MESSAGE_TYPE_WARNING)
			destroyed(H.held_mob, src, BURN)
			rel_clear(H, nameof(H.held_mob))
			spent(H)

	. = ..()

/// What is being cooked: the things in the ingredient slot (its parts, board and pAI card are in its internals, not here). A fresh list.
/obj/machinery/microwave/proc/cookingContents() as /list /*returns: list(/atom/movable|num)*/
	return slot_contents(CONTAINER_SLOT_MICROWAVE)

/// Every move in or out of the ingredient slot: a newcomer gets the first free cell, a leaver gives its cell up.
/obj/machinery/microwave/on_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	. = ..()
	if(slot_id != CONTAINER_SLOT_MICROWAVE)
		return
	if(!inserted && STATE_REF(thing, movable_misc, grid_holder) == src)
		cell_place_set(thing, null, null)
	if(inserted)
		cell_grid_of(src)?.settle(src)

#undef MICROWAVE_FLAGS
#undef MICROWAVE_NORMAL
#undef MICROWAVE_MUCK
#undef MICROWAVE_PRE

#undef NOT_BROKEN
#undef KINDA_BROKEN
#undef REALLY_BROKEN

#undef MAX_MICROWAVE_DIRTINESS
