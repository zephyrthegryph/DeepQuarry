/obj/machinery/appliance/cooker/oven
	name = "oven"
	desc = "Cookies are ready, dear."
	icon = 'icons/obj/cooking_machines.dmi'
	icon_state = "ovenopen"
	cook_type = "baked"
	appliancetype = OVEN
	food_color = "#A34719"
	can_burn_food = TRUE
	/// The icon_state family the oven draws: "<prefix>open", "<prefix>closed_off", "<prefix>closed_on", "<prefix>closed_cooking".
	var/state_prefix = "oven" as text
	var/datum/looping_sound/oven/oven_loop
	heating_power = 6 KILOWATTS
	//Based on a double deck electric convection oven

	resistance = 2 KILOWATTS // Approx. 2 minutes to heat up.
	//uses ~30% power to stay warm
	optimal_power = 0.8 // Oven cooks .2 faster than the default speed.

	light_x = 3
	light_y = 4
	max_contents = 5
	container_type = /obj/item/reagent_containers/cooking_container/oven

	starts_off = TRUE


	tgui_id = "CookingOven"

	output_options = list(
		"Pizza" = /obj/item/reagent_containers/food/snacks/variable/pizza,
		"Bread" = /obj/item/reagent_containers/food/snacks/variable/bread,
		"Pie" = /obj/item/reagent_containers/food/snacks/variable/pie,
		"Cake" = /obj/item/reagent_containers/food/snacks/variable/cake,
		"Hot Pocket" = /obj/item/reagent_containers/food/snacks/variable/pocket,
		"Kebab" = /obj/item/reagent_containers/food/snacks/variable/kebab,
		"Waffles" = /obj/item/reagent_containers/food/snacks/variable/waffles,
		"Cookie" = /obj/item/reagent_containers/food/snacks/variable/cookie,
		"Donut" = /obj/item/reagent_containers/food/snacks/variable/donut,
		)

CAPABILITIES(/obj/machinery/appliance/cooker/oven)
	ui_shape(is_open = bool(), state_prefix = schema_text())
	click_order(BIND_HAND, "toggle_door_alt", "toggle_door_alt_no_touch")
	configure(uses_power(active = 6 KILOWATTS, idle = 2 KILOWATTS))
	on_change(nameof(open), ANY, then(PROC_REF(loop_sync)))
	owns_one(nameof(oven_loop), /datum/looping_sound/oven, starts = /datum/looping_sound/oven)
	op("part_replace", item(/obj/item), label("Use"), then(PROC_REF(appliance_interaction_part_replace)))
	op("toggle_door_alt", hand(), ungated(), gesture(GESTURE_ALT), label("Toggle door"), when(all_of(req(/mob/living, of = ON_ACTOR), req_actor_kind(/mob/living/silicon/ai, not = TRUE))), then(PROC_REF(oven_interaction_toggle_door)))
	op("toggle_door_alt_no_touch", hand(), ungated(), gesture(GESTURE_ALT), label("Toggle door"), when(not(all_of(req(/mob/living, of = ON_ACTOR), req_actor_kind(/mob/living/silicon/ai, not = TRUE)))), then(PROC_REF(oven_interaction_no_touch)))
	op("toggle_door", ui_act("toggle_door"), needs(req(/mob/living, of = ON_ACTOR, silent = TRUE), req_actor_kind(/mob/living/silicon/ai, not = TRUE, because = MSG(req_silent))), then(PROC_REF(ui_act_toggle_door)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/oven)))



/obj/machinery/appliance/cooker/oven/ui_data(datum/act/eval/A)
	var/list/data = ..()
	data["is_open"] = open
	data["state_prefix"] = state_prefix
	return data

/obj/machinery/appliance/cooker/oven/proc/ui_act_toggle_door(datum/act/op/A) as num
	var/mob/user = A.actor
	try_toggle_door(user)
	return TRUE

/// The door and what the oven is doing: open, shut and off, shut and on, shut and cooking.
/obj/machinery/appliance/cooker/oven/draw(datum/look/look)
	..()
	if(open)
		look.state("[state_prefix]open")
	else if(has_condition())
		look.state("[state_prefix]closed_off")
	else
		look.state(cooking == TRUE ? "[state_prefix]closed_cooking" : "[state_prefix]closed_on")

/// The oven roars while it cooks with its door shut.
/obj/machinery/appliance/cooker/oven/loop_sync(datum/act/A)
	if(!open && !has_condition() && cooking == TRUE)
		oven_loop?.start(src)
	else
		oven_loop?.stop(src)

/// Old click_alt.
/obj/machinery/appliance/cooker/oven/proc/oven_interaction_toggle_door(datum/act/op/A) as num
	var/mob/user = A.actor
	try_toggle_door(user)
	user.setClickCooldown(DEFAULT_ATTACK_COOLDOWN)
	return OP_OK

/// The old alt-click consumed its cooldown even when this actor could not touch the door.
/obj/machinery/appliance/cooker/oven/proc/oven_interaction_no_touch(datum/act/op/A) as num
	A.actor.setClickCooldown(DEFAULT_ATTACK_COOLDOWN)
	return OP_OK

/// Start closed just so people don't try to preheat with it open, lol.
/obj/machinery/appliance/cooker/oven/var/open = FALSE as num

/// With the door open it doesn't step at all (the door's heat loss is the body's coupling).
/obj/machinery/appliance/cooker/oven/cooker_needs_step()
	if(open)
		return FALSE
	return ..()

/obj/machinery/appliance/cooker/oven/proc/try_toggle_door(mob/user) as null
	if(!user.IsAdvancedToolUser())
		to_chat(user, span_notice("You lack the dexterity to do that."))
		return

	if(!Adjacent(user))
		to_chat(user, span_notice("You can't reach the [src] from there, get closer!"))
		return

	if(open)
		set_open(FALSE)
		heat_recouple()
		set_cooking(TRUE)
	else
		set_open(TRUE)
		heat_recouple()
		//When the oven door is opened, heat is lost MUCH faster and you stop cooking (because the door is open)
		set_cooking(FALSE)

	play_sfx(src, SFX_MACHINES_HATCH_OPEN, volume = 20)
	to_chat(user, span_notice("You [open? "open":"close"] the oven door"))

/obj/machinery/appliance/cooker/oven/proc/manip(obj/item/I) as num
	// check if someone's trying to manipulate the machine

	if(I.has_tool_quality(TOOL_CROWBAR) || I.has_tool_quality(TOOL_SCREWDRIVER) || istype(I, /obj/item/storage/part_replacer))
		return TRUE
	else
		return FALSE

/obj/machinery/appliance/cooker/oven/insert_refusal(obj/item/I)
	if(!open && !manip(I))
		return msg_reason("You can't put anything in while the door is closed!")
	return ..()

/// An open door loses heat to the room eight times faster (the body's coupling).
/obj/machinery/appliance/cooker/oven/cooker_conductance()
	return open ? COOKER_CONDUCTANCE * 8 : COOKER_CONDUCTANCE

/obj/machinery/appliance/cooker/oven/can_remove_items(mob/user, show_warning = TRUE as num)
	if(!open)
		if(show_warning)
			to_chat(user, span_warning("You can't take anything out while the door is closed!"))
		return 0

	else
		return ..()

//Oven has lots of recipes and combine options. The chance for interference is high, so
//If a combine target is set the oven will do it instead of checking recipes
/obj/machinery/appliance/cooker/oven/finish_cooking(datum/cooking_item/CI)
	if(CI.combine_target)
		CI.result_type = 3//Combination type. We're making something out of our ingredients
		visible_message(span_infoplain(span_bold("\The [src]") + " pings!"))
		combination_cook(CI)
		return
	else
		..()


