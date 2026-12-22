/obj/item/circuitboard/machine/vitals_monitor
	name = T_BOARD("vitals monitor")
	build_path = /obj/machinery/vitals_monitor
	board_type = new /datum/frame/frame_types/machine
	req_components = list(
		/obj/item/stock_parts/console_screen = 1,
		/obj/item/cell/high = 1
	)

/obj/machinery/vitals_monitor
	name = "vitals monitor"
	desc = "A bulky yet mobile machine, showing some odd graphs."
	icon = 'icons/obj/heartmonitor.dmi'
	icon_state = "base"
	anchored = FALSE

	var/beep = TRUE as num

/// The patient on the monitor (a relation view), or null.
/obj/machinery/vitals_monitor/var/mob/living/carbon/human/victim
/// Tracks its patient while connected to someone.

/obj/machinery/vitals_monitor/examine(mob/user)
	. = ..()
	if(victim())
		if(power_lost())
			. += span_notice("It's unpowered.")
			return
		. += span_notice("Vitals of [victim()]:")
		var/datum/diagnosis/D = victim().diagnose(/datum/diagnostic_profile/vitals_monitor)
		var/vitals_text = D?.render_vitals_text()
		spent(D, user)
		if(vitals_text)
			. += span_notice(vitals_text)

		. += span_notice("Brain activity: [brain_band()]")
		. += span_notice("Breathing: [breathing_band()]")

/// Tracks its patient while it has one (the declaration above).
/obj/machinery/vitals_monitor/proc/work_step(datum/act/timer/A) as null
	if(!victim() || QDELETED(victim()))
		rel_clear(src, nameof(victim))
		set_use_power(USE_POWER_IDLE)
	if(victim() && !Adjacent(victim()))
		rel_clear(src, nameof(victim))
		set_use_power(USE_POWER_IDLE)
	if(beep && victim() && victim().body.measured_pulse())
		play_sfx(src, SFX_MACHINES_QUIET_BEEP, volume = 0)

/// The native drop's actor and arguments, handed over by the engine (drag_onto(), code/engine/lifeforms/input.dm).
/obj/machinery/vitals_monitor/proc/drop_input(datum/act/input/A) as num
	drop_patient_with_actor(A.actor, A.over)
	return TRUE

/obj/machinery/vitals_monitor/proc/drop_patient_with_actor(mob/user, atom/over_object) as null
	if(!CanMouseDrop(over_object, user))
		return
	if(victim())
		rel_clear(src, nameof(victim))
		set_use_power(USE_POWER_IDLE)
	else if(ishuman(over_object))
		rel_set(src, nameof(victim), over_object)
		set_use_power(USE_POWER_ACTIVE)
		visible_message(span_notice("\The [src] is now showing data for [victim()]."))

/obj/machinery/vitals_monitor/draw(datum/look/look)
	..()
	if(power_lost())
		return
	look.overlay("screen")

	if(!victim())
		return

	var/rate = victim().body.measured_pulse()
	if(!rate)
		look.overlay("pulse_flatline")
		look.overlay("pulse_warning")
	else if(rate >= 150)
		look.overlay("pulse_thready")
		look.overlay("pulse_warning")
	else
		look.overlay(rate >= 100 ? "pulse_veryfast" : "pulse_normal")

	switch(brain_band())
		if("anomalous")
			look.overlay("brain_verybad")
			look.overlay("brain_warning")
		if("weak")
			look.overlay("brain_bad")
		if("normal")
			look.overlay("brain_ok")
		else
			look.overlay("brain_warning")

	switch(breathing_band())
		if("none")
			look.overlay("breathing_warning")
		if("erratic", "rapid")
			look.overlay("breathing_shallow")
			look.overlay("breathing_warning")
		if("shallow", "slow")
			look.overlay("breathing_shallow")
		else
			look.overlay("breathing_normal")

/obj/machinery/vitals_monitor/proc/brain_band() as text
	var/mob/living/carbon/human/H = victim()
	if(!H || H.body.reads_flat())
		return "none"
	var/obj/item/organ/internal/brain/brain = H.organ_in(O_BRAIN)
	if(!istype(brain) || (brain.status & ORGAN_DEAD))
		return "none"
	if(H.injury_load(INJURY_CATEGORY_NEURAL) || is_changeling(H) || has_trait(H, UNIQUE_MINDSTRUCTURE))
		return "anomalous"
	return H.stat == UNCONSCIOUS ? "weak" : "normal"

/obj/machinery/vitals_monitor/proc/breathing_band() as text
	var/mob/living/carbon/human/H = victim()
	if(!H)
		return "none"
	return H.body.breathing_quality()

CAPABILITIES(/obj/machinery/vitals_monitor)
	configure(uses_power(channel = EQUIP, idle = 10, active = 100))
	started_work(step = PROC_REF(work_step), starts = TRUE, when = nameof(victim), wakes_on = list(nameof(victim)))
	op("vitals_monitor_toggle_beep", inputs(hand(), menu()), ungated(), answers(INTENT_TOGGLE), label("Toggle Monitor Beeping"), then(PROC_REF(vitals_monitor_toggle_beep)))
	drag_onto(PROC_REF(drop_input))
	default_parts()
	ref_one(nameof(victim), /mob/living/carbon/human)

/// Old verb "Toggle Monitor Beeping".
/obj/machinery/vitals_monitor/proc/vitals_monitor_toggle_beep(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!istype(user))
		return

	if(CanInteract(user, GLOB.tgui_physical_state))
		beep = !beep
		to_chat(user, span_notice("You turn the sound on \the [src] [beep ? "on" : "off"]."))

/// victim (a relation view: it reads null once the target is deleted).
/obj/machinery/vitals_monitor/proc/victim() as /mob/living/carbon/human
	return victim
