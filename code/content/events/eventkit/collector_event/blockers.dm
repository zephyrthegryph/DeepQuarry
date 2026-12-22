/obj/structure/event_collector_blocker
	var/blocker_channel = "collector" as text
	var/base_icon = "blocker" as text

	icon = 'icons/obj/general_collector.dmi'
	icon_state = "blocker_on"
	desc = "blocker? I barely know er"

	anchored = TRUE
	density = TRUE

	var/tools_to_fix = FALSE as num

	//how much we're currently blocking
	var/block_amount = 0 as num

	//how much we'll block when broken
	var/default_block_amount = 100 as num

	//tool to what's fucked up
	var/static/list/problem_descs = list( //: list(text = text)
		TOOL_CROWBAR = "a panel is dislodged.",
		TOOL_MULTITOOL = "a light next to a dataport is flashing some errors.",
		TOOL_SCREWDRIVER = "there's some loose screws inside.",
		TOOL_WIRECUTTER = "some loose wires are shorting things out.",
		TOOL_WRENCH = "One of the supporting bolts are concerningly loose.",
		TOOL_CABLE_COIL = "There's some wires that need replacement.",
		TOOL_WELDER = "One of the brackets has a cracked weld."
	)

	//tool to how we unfuck it
	var/static/list/fix_descs = list( //: list(text = text)
		TOOL_CROWBAR = "you lodge the panel back in place.",
		TOOL_MULTITOOL = "you reset the panel with the multitool.",
		TOOL_SCREWDRIVER = "you tighten the loose screws.",
		TOOL_WIRECUTTER = "you remove the excess wiring.",
		TOOL_WRENCH = "you tighten up the supporting bolts.",
		TOOL_CABLE_COIL = "you replace the worn wires.",
		TOOL_WELDER = "you fix up the worn weld."
	)

	//what tools we need
	var/list/active_repair_steps = list() /* ALLOW(instance_list): d: event prop repair state */ //: list(text)

REGISTRY_MEMBERSHIP(/obj/structure/event_collector_blocker, REGISTRY_EVENT_COLLECTOR_BLOCKERS)

/// The look (the draw sweep: from its template).
/obj/structure/event_collector_blocker/draw(datum/look/look)
	..()
	look.state("[base_icon]_[block_amount ? "off" : "on"]")

/obj/structure/event_collector_blocker/proc/induce_failure(intensity = -1 as num) as null //progress to remove from the machine
	if(intensity == -1)
		intensity = default_block_amount

	set_block_amount(intensity)
	if(tools_to_fix)
		active_repair_steps = list()
		for(var/i in 1 to 4)
			active_repair_steps += pick(list(TOOL_CROWBAR,TOOL_MULTITOOL,TOOL_SCREWDRIVER,TOOL_WRENCH,TOOL_CABLE_COIL,TOOL_WELDER)) //todo, make this a different list on the obj "Possible failures" or whatever.

/obj/structure/event_collector_blocker/proc/fix() as null
	set_block_amount(0)
	active_repair_steps = list()

/obj/structure/event_collector_blocker/examine(mob/user, infix as text, suffix as text)
	. = ..()
	if(block_amount)
		if(tools_to_fix)
			if(active_repair_steps.len >= 1)
				. += span_warning(problem_descs[active_repair_steps[active_repair_steps.len]])
			else
				. += span_warning("It looks kinda messed up!")
		else
			. += span_warning("Looks like the breaker flipped!")
	else
		. += span_notice("Looks like it's functioning normally")

/obj/structure/event_collector_blocker/proc/get_repair_message(mob/user) as text
	return "[user] repairs \the [src]!"

CAPABILITIES(/obj/structure/event_collector_blocker)
	configure(movable_motion(unacidable = TRUE))
	op("hand", hand(), label("Use"), then(PROC_REF(interaction_hand)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	// One repair step (interaction_item() checks the tool and starts this): the user keeps the tool and stays two seconds.
	op("repair_step", ai(), takes("step_count"), wait(2 SECONDS), then(PROC_REF(repair_step_done)))

/// Old attack_hand.
/obj/structure/event_collector_blocker/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!tools_to_fix && block_amount > 0)
		user.visible_message(get_repair_message(user)) //swap this with a message var, or just change it to be suitable
		fix()
	return OP_DECLINE


/obj/structure/event_collector_blocker/proc/repair_step_done(datum/act/op/A) as null
	var/obj/item/O = A.held
	var/mob/user = A.actor
	var/step_count = A.arg("step_count")
	if(active_repair_steps.len != step_count)
		return
	post_repair_handling(O,active_repair_steps[active_repair_steps.len],user)
	to_chat(user,span_notice(fix_descs[active_repair_steps[active_repair_steps.len]]))
	active_repair_steps.len = active_repair_steps.len - 1
	if(active_repair_steps.len == 0)
		fix()

/// Old attackby.
/obj/structure/event_collector_blocker/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	if(tools_to_fix)
		if(active_repair_steps.len >= 1)
			if(O.has_tool_quality(active_repair_steps[active_repair_steps.len]))
				if(!pre_repair_handling(O,active_repair_steps[active_repair_steps.len],user)) return OP_PASS
				perform_op(user, src, "repair_step", O, ORIGIN_SYSTEM, with = list("step_count" = active_repair_steps.len))
			else
				to_chat(user,span_notice("this doesn't look like the right tool for the job..."))
	return OP_PASS

/obj/structure/event_collector_blocker/proc/pre_repair_handling(obj/item/O,toolType,mob/user) as num //can we use this tool?
	switch(toolType)
		if(TOOL_WELDER)
			var/obj/item/weldingtool/welder = O.get_welder()
			if(welder)
				if(welder.isOn())
					if(welder.get_fuel() > 5)
						return TRUE
					else
						to_chat(user,span_warning("There's not enough fuel to finish the repair!"))
				else
					to_chat(user,span_warning("It's hard to weld cold things! Turning the welder on might help!"))
			else
				return FALSE

		if(TOOL_CABLE_COIL)
			if(istype(O, /obj/item/stack/cable_coil))
				var/obj/item/stack/cable_coil/coil = O
				if(coil.can_use(5))
					return TRUE
				else
					to_chat(user,span_warning("There's not enough cable in the coil to fix this mess!"))
					return FALSE
	return TRUE

/obj/structure/event_collector_blocker/proc/post_repair_handling(obj/item/O,toolType /*: text */,mob/user) as null
	switch(toolType) //snowflake code time
		if(TOOL_WELDER)
			var/obj/item/weldingtool/welder = O.get_welder()
			if(welder)
				welder.remove_fuel(5,user)
				playsound(src, sounds_of(welder).use, 50, 1)

		if(TOOL_CABLE_COIL)
			if(istype(O, /obj/item/stack/cable_coil))
				var/obj/item/stack/cable_coil/coil = O
				coil.use(5)

/obj/structure/event_collector_blocker/breaker //for these, if you change the base_icon you'll be good to go. ae, base_icon = breaker or circuit or whatever
	name = "Breaker"
	desc = "I barely know er!"

/obj/structure/event_collector_blocker/breaker/get_repair_message(mob/user)
	return "[user] flips \the [src] back on!"

/obj/structure/event_collector_blocker/circuit_panel
	name = "Circuit Panel"
	desc = "Looks complicated!"
	tools_to_fix = TRUE
