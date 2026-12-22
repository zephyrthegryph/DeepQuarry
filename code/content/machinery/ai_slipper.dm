/obj/machinery/ai_slipper
	desc = "A dispenser the AI uses to foam the floor and trip intruders."
	name = "\improper AI Liquid Dispenser"
	icon = 'icons/obj/device.dmi'
	icon_state = "liquid_dispenser"
	anchored = TRUE
	use_power = USE_POWER_IDLE
	var/uses = 20 as num
	var/disabled = 1 as num
	var/lethal = 0 as num
	locked = 1
	var/cooldown_time = 0 as num
	var/cooldown_timeleft = 0 as num
	req_access = list(ACCESS_AI_UPLOAD)

/obj/machinery/ai_slipper/var/cooldown_on = FALSE as num
/obj/machinery/ai_slipper/var/cooldown_stopped = FALSE as num

/obj/machinery/ai_slipper/proc/appearance_on() as num
	return (!power_lost() && !broken_now() && !disabled) ? 1 : 0

/// The look (the draw sweep: from its template).
/obj/machinery/ai_slipper/draw(datum/look/look)
	..()
	look.state("liquid_dispenser[appearance_on() ? "_on" : ""]")

/obj/machinery/ai_slipper/proc/setState(enabled, uses as num) as null
	set_disabled(!enabled)
	set_uses(uses)
	power_change()

// The old attack_hand opened AiSlipper.tsx. The old attackby kept the
// ID-swipe lock/unlock behavior and just closed the UI on lock.

/obj/machinery/ai_slipper/proc/interaction_toggle_lock(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!operable())
		return OP_OK
	if(allowed(user))
		set_locked(!locked)
		to_chat(user, "You [ locked ? "lock" : "unlock"] the device.")
		if(locked)
			SStgui.close_uis(src)
		else if(user.check_current_machine(src))
			attack_hand(user)
	else
		to_chat(user, span_warning("Access denied."))
	return OP_OK

/// A silicon swipe keeps its hand-touch path without changing the human ID lock.
/obj/machinery/ai_slipper/proc/interaction_silicon_swipe(datum/act/op/A) as num
	if(operable())
		attack_hand(A.actor)
	return OP_OK

/obj/machinery/ai_slipper/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!operable())
		return OP_OK
	if(exterior_dist(src, user) > 1 && !istype(user, /mob/living/silicon))
		to_chat(user, "Too far away.")
		user.unset_machine()
		SStgui.close_uis(src)
		return OP_OK
	tgui_interact(user)
	return OP_OK

CAPABILITIES(/obj/machinery/ai_slipper)
	configure(uses_power(idle = 10))
	on_change(proc_value(PROC_REF(emagged)), ANY, then(PROC_REF(reset_cooldown_repeat)))
	on_change(nameof(density), ANY, then(PROC_REF(reset_cooldown_repeat)))
	on_change(nameof(use_power), ANY, then(PROC_REF(reset_cooldown_repeat)))
	every(0.5 SECONDS, then(PROC_REF(slip_process)), when = all_of(nameof(cooldown_on), not(nameof(cooldown_stopped))))
	on_change(nameof(cooldown_on), ANY, then(PROC_REF(reset_cooldown_repeat)))
	interface("AiSlipper", title = "AI Liquid Dispenser")
	ui_shape(area_name = schema_text(), locked = bool(), is_silicon = bool(), disabled = bool(), cooldown_on = bool(), uses = int(), cooldown_timeleft = num())
	extend("ui_open", priority(OP_PRIORITY_DEFAULT - 3))
	op("toggle_on", ui_act("toggle_on"), then(PROC_REF(ui_act_toggle_on)))
	op("toggle_use", ui_act("toggle_use"), then(PROC_REF(ui_act_toggle_use)))
	extend(TAG_UI, needs(any_of(req_is(nameof(locked), FALSE, because = MSG(ai_slipper/panel_locked)), req_actor_kind(/mob/living/silicon, because = MSG(ai_slipper/panel_locked)))))
	op("ai_slipper_toggle_lock", item(/obj/item), when(req_actor_kind(/mob/living/silicon, not = TRUE)), priority(OP_PRIORITY_DEFAULT - 1), label("Swipe ID"), then(PROC_REF(interaction_toggle_lock)))
	op("ai_slipper_silicon_swipe", item(/obj/item), when(req_actor_kind(/mob/living/silicon)), priority(OP_PRIORITY_DEFAULT - 1), label("Swipe ID"), then(PROC_REF(interaction_silicon_swipe)))
	op("ai_slipper_use", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 2), label("Use"), then(PROC_REF(interaction_use)))

MSG_DEF_SELF(ai_slipper/panel_locked, "Control panel is locked!")

/obj/machinery/ai_slipper/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()
	var/area/here = get_area(src)
	data["area_name"] = here?.name || "Unknown"
	data["locked"] = !!locked
	data["is_silicon"] = ui_viewer_fact(user, "silicon")
	data["disabled"] = !!disabled
	data["cooldown_on"] = !!cooldown_on
	data["uses"] = uses
	data["cooldown_timeleft"] = cooldown_timeleft
	return data

/obj/machinery/ai_slipper/proc/ui_act_toggle_on(datum/act/op/A) as num
	set_disabled(!disabled)
	return TRUE

/obj/machinery/ai_slipper/proc/ui_act_toggle_use(datum/act/op/A) as num
	if(cooldown_on || disabled || uses <= 0)
		return TRUE
	new /obj/effect/effect/foam(src.loc)
	set_uses(uses - 1)
	cooldown_time = world.timeofday + 10 SECONDS
	set_cooldown_on(1)
	return TRUE

/obj/machinery/ai_slipper/proc/reset_cooldown_repeat(datum/act/A) as null
	set_cooldown_stopped(FALSE)

/obj/machinery/ai_slipper/proc/slip_process(datum/act/timer/A) as null
	var/ticksleft = cooldown_time - world.timeofday
	if(ticksleft > 0)
		if(ticksleft > 1e5)
			cooldown_time = world.timeofday + 1 SECOND	// midnight rollover
		set_cooldown_timeleft((ticksleft / 10))
		return
	if(uses <= 0)
		set_cooldown_stopped(TRUE)
		return
	set_cooldown_on(0)
	power_change()
