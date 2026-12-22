/*
The mixer subtype is used for  the candymaker and cereal maker. They are similar to cookers but with a few
fundamental differences
1. They have a single container which cant be removed. it will eject multiple contents
2. Items can't be added or removed once the process starts
3. Items are all placed in the same container when added directly
4. They do combining mode only. And will always combine the entire contents of the container into an output
*/

/obj/machinery/appliance/mixer
	max_contents = 1
	starts_off = TRUE
	cooking_coeff = 0.75 // Original value 0.4
	var/datum/looping_sound/mixer/mixer_loop
	tgui_id = "KitchenMixer"

CAPABILITIES(/obj/machinery/appliance/mixer)
	ui_shape(icon_used = any)
	setup(PROC_REF(prepare_mixer_selection))
	configure(uses_power(active = 3000, idle = 50))
	owns_many(nameof(cooking_objs), starts = PROC_REF(make_cooking_objs))
	owns_one(nameof(mixer_loop), /datum/looping_sound/mixer, starts = /datum/looping_sound/mixer)

/obj/machinery/appliance/mixer/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += span_notice("It is currently set to make a [selected_option]")

/obj/machinery/appliance/mixer/proc/prepare_mixer_selection() as null
	set_cooking(FALSE)
	set_selected_option(DEFAULTPICK(output_options, null))
	var/datum/cooking_item/CI = LAZYACCESS(cooking_objs, 1)
	CI.combine_target = selected_option


//Mixers cannot-not do combining mode. So the default option is removed from this. A combine target must be chosen
/obj/machinery/appliance/mixer/choose_output(mob/user, new_output)
	if (!user.IsAdvancedToolUser())
		to_chat(user, span_notice("You can't operate [src]."))
		return

	if(!LAZYACCESS(output_options, new_output))
		return

	set_selected_option(new_output)
	to_chat(user, span_notice("You prepare \the [src] to make \a [selected_option]."))
	var/datum/cooking_item/CI = LAZYACCESS(cooking_objs, 1)
	CI.combine_target = selected_option

/obj/machinery/appliance/mixer/has_space(obj/item/I)
	var/datum/cooking_item/CI = LAZYACCESS(cooking_objs, 1)
	if (!CI || !CI.container())
		return 0

	if (CI.container().can_fit(I))
		return CI

	return 0

/obj/machinery/appliance/mixer/can_remove_items(mob/user, show_warning = TRUE as num)
	if(has_condition())
		return 1
	else
		if(show_warning)
			to_chat(user, span_warning("You can't remove ingredients while it's turned on! Turn it off first or wait for it to finish."))
		return 0

//Container is not removable
/obj/machinery/appliance/mixer/removal_asks(datum/act/op/A)
	if(!..())
		return FALSE
	for(var/datum/cooking_item/CI as anything in cooking_objs)
		if(CI.container() && !CI.container().check_contents())
			return FALSE
	return TRUE

/obj/machinery/appliance/mixer/removal_question(datum/act/op/A)
	return "Which item would you like to remove? If you want to remove chemicals, use an empty beaker."

/obj/machinery/appliance/mixer/removal_options(datum/act/op/A)
	var/list/menuoptions /*: list(text = /obj/item) */ = list()
	for(var/datum/cooking_item/CI as anything in cooking_objs)
		if(CI.container())
			for (var/obj/item/I in CI.container())
				menuoptions[I.name] = I
	return menuoptions

/obj/machinery/appliance/mixer/removal_menu(datum/act/op/A)
	var/mob/user = A.actor
	if (can_remove_items(user))
		for(var/datum/cooking_item/CI as anything in cooking_objs)
			if (CI.container())
				if (!CI.container().check_contents())
					to_chat(user, span_filter_notice("There's nothing in [src] you can remove!"))
					return

		var/list/menuoptions = removal_options(A)
		var/selection = A.step_value("selection")
		if (selection)
			var/obj/item/I = menuoptions[selection]
			if (!user || !user.put_in_hands(I))
				I.forceMove(get_turf(src))
		return 1
	return 0

/obj/machinery/appliance/mixer/ui_data(datum/act/eval/A)
	var/list/data = ..()
	data["icon_used"] = off_icon
	return data

/// Requirement: something in the bowl to mix.
/// Mixer power requirement: reject empty contents, otherwise inherit the null success.
/obj/machinery/appliance/mixer/can_toggle_power_verb(mob/user, atom/target, obj/item/held)
	var/datum/cooking_item/CI = LAZYACCESS(cooking_objs, 1)
	if(!CI.container().check_contents())
		return "there's nothing in it, add ingredients before turning [src] on"
	return ..()

/obj/machinery/appliance/mixer/appliance_toggle_power_effect(datum/act/op/A)
	var/mob/user = A.actor

	var/datum/cooking_item/CI = LAZYACCESS(cooking_objs, 1)

	if(switched_off())//Its turned off
		set_switched_on(TRUE)
		if(user)
			act_message(user, src, MSG_SELF(span_filter_notice("You turn on %T%.")), MSG_OTHERS(span_filter_notice("%U% turns %T% on.")))
			get_cooking_work(CI)
			set_use_power(2)
	else //Its on, turn it off
		set_switched_on(FALSE)
		set_use_power(0)
		if(user)
			act_message(user, src, MSG_SELF(span_filter_notice("You turn off %T%.")), MSG_OTHERS(span_filter_notice("%U% turns %T% off.")))
	play_sfx(src, SFX_MACHINES_CLICK, 0.8)

/obj/machinery/appliance/mixer/insert_refusal(obj/item/I)
	if(!has_condition())
		return msg_reason("You can't add items while \the [src] is running. Wait for it to finish or turn the power off to abort.")
	return ..()

/obj/machinery/appliance/mixer/finish_cooking(datum/cooking_item/CI)
	..()
	set_switched_on(FALSE)
	play_sfx(src, SFX_MACHINES_CLICK, 0.8)
	set_use_power(0)
	CI.reset()

/// A mixer shows on while it is on.
/obj/machinery/appliance/mixer/draw(datum/look/look)
	..()
	look.state(has_condition() ? off_icon : on_icon)

/// The mixer turns while it is on.
/obj/machinery/appliance/mixer/loop_sync(datum/act/A)
	if(!has_condition())
		mixer_loop?.start(src)
	else
		mixer_loop?.stop(src)

/obj/machinery/appliance/mixer/work_step(datum/act/timer/A)
	if(has_condition() || !cooking || !length(cooking_objs))
		return PROCESS_KILL
	for(var/i in cooking_objs)
		do_cooking_tick(i)

/// The mixer's one cooking slot (owns_many(starts =)).
/obj/machinery/appliance/mixer/proc/make_cooking_objs(current /*: list(/datum|path)|null */) as /list /*returns: list(/datum/cooking_item)*/
	return list(new /datum/cooking_item(new /obj/item/reagent_containers/cooking_container(src)))
