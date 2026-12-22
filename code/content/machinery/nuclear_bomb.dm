GLOBAL_VAR(bomb_set) //: num|null

/obj/machinery/nuclearbomb
	// The armed device owns its detonation lifecycle; ambient blasts cannot remove it.
	resistance_flags = INDESTRUCTIBLE
	name = "\improper Nuclear Fission Explosive"
	desc = "Uh oh. RUN!!!!"
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "nuclearbomb0"
	density = TRUE
	var/deployable = 0.0 as num
	var/extended = 0.0 as num
	var/lighthack = 0 as num
	var/opened = 0 as num
	var/timeleft = 60.0 as num
	var/timing = 0.0 as num
	var/r_code = "ADMIN" as text
	var/code = "" as text|null
	var/yes_code = 0.0 as num
	var/safety = 1.0 as num
	var/obj/item/disk/nuclear/auth
	var/list/wires_list //: list(text = num)
	var/light_wire //: text|null
	var/safety_wire //: text|null
	var/timing_wire //: text|null
	var/removal_stage = 0 as num // 0 is no removal, 1 is covers removed, 2 is covers open,
	  					// 3 is sealant open, 4 is unwrenched, 5 is removed from bolts.
	// TGUI: which view the same TGUI window shows. attack_hand sets
	// it FALSE for the main control panel; wirecutter/multitool use sets it
	// TRUE for the wire-defusion panel.
	var/wire_view = FALSE as num
	use_power = USE_POWER_OFF

/obj/machinery/nuclearbomb/proc/seed_wire_states() as null
	set_wires_list_at("Red", 0)
	set_wires_list_at("Blue", 0)
	set_wires_list_at("Green", 0)
	set_wires_list_at("Marigold", 0)
	set_wires_list_at("Fuschia", 0)
	set_wires_list_at("Black", 0)
	set_wires_list_at("Pearl", 0)

/obj/machinery/nuclearbomb/proc/roll_initial_code(datum/roller/R) as text
	return "[R.number(10000, 99999)]"

/obj/machinery/nuclearbomb/proc/roll_initial_light_wire(datum/roller/R) as text
	return R.choose(list("Red", "Blue", "Green", "Marigold", "Black", "Fuschia", "Pearl"))

/obj/machinery/nuclearbomb/proc/roll_initial_timing_wire(datum/roller/R) as text
	return R.choose(list("Red", "Blue", "Green", "Marigold", "Black", "Fuschia", "Pearl") - light_wire)

/obj/machinery/nuclearbomb/proc/roll_initial_safety_wire(datum/roller/R) as text
	return R.choose(list("Red", "Blue", "Green", "Marigold", "Black", "Fuschia", "Pearl") - light_wire - timing_wire)

/obj/machinery/nuclearbomb/proc/work_step(datum/act/timer/A) as num
	if(timing)
		GLOB.bomb_set = 1 //So long as there is one nuke timing, it means one nuke is armed.
		set_timeleft(timeleft - 1)
		play_sfx(src, SFX_ITEMS_TIMER)
		if(timeleft <= 0)
			explode()
		for(var/mob/M in exterior_viewers(1, src))
			if((M.client && M.check_current_machine(src)))
				attack_hand(M)
	return PROCESS_KILL


/obj/machinery/nuclearbomb/proc/is_extended(datum/act/op/A) /*returns: path*/
	if(extended)
		return null
	return /datum/msg/req_failed

/obj/machinery/nuclearbomb/proc/interaction_insert_disk(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	if(!insert_auth_disk(user, O))
		return TRUE
	add_fingerprint(user)
	return TRUE

/// Check the disk's actual source before recording its authentication relation.
/obj/machinery/nuclearbomb/proc/insert_auth_disk(mob/user, obj/item/disk) as num
	if(!own_bring_in(src, nameof(auth), disk, null, user, TRUE, null, FALSE))
		return FALSE
	rel_set(src, nameof(auth), disk)
	return TRUE

/// Without the authentication disk in, the panel stays locked in (and buzzes).
/obj/machinery/nuclearbomb/proc/panel_auth_refusal(datum/act/op/A) as text
	if(read_once(auth()))
		return null
	return "\the [src] emits a buzzing noise, the panel staying locked in"

/// The look: the control panel is unscrewed while the panel stage is open.
/obj/machinery/nuclearbomb/draw(datum/look/look)
	..()
	look.overlay("npanel_open", when = (opened == 1))

/obj/machinery/nuclearbomb/proc/panel_opened(datum/act/op/A) as num
	playsound(src, sounds_of(A.held).use, 50, 1)
	add_fingerprint(A.actor)
	to_chat(A.actor, "You unscrew the control panel of [src].")
	return OP_OK

/obj/machinery/nuclearbomb/proc/panel_closed(datum/act/op/A) as num
	playsound(src, sounds_of(A.held).use, 50, 1)
	add_fingerprint(A.actor)
	to_chat(A.actor, "You screw the control panel of [src] back on.")
	if(!auth())
		flick("nuclearbombc", src)
	return OP_OK

/// The wirecutters or a multitool: behind the open cover, the wiring window.
/obj/machinery/nuclearbomb/proc/wire_tool_used(datum/act/op/A) as num
	add_fingerprint(A.actor)
	if(opened == 1)
		nukehack_win(A.actor)
	return OP_OK

/// Each removal step leaves the worker's prints on the bomb.
/obj/machinery/nuclearbomb/proc/removal_started(datum/act/op/A) as num
	add_fingerprint(A.actor)
	var/obj/item/tool = A.held
	if(tool && sounds_of(tool).use)
		playsound(src, sounds_of(tool).use, 50, 1)
	return OP_OK

/obj/machinery/nuclearbomb/proc/covers_cut_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start cutting loose the anchoring bolt covers with %I%...", "%U% starts cutting loose the anchoring bolt covers on %T%.")

/obj/machinery/nuclearbomb/proc/covers_forced_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start forcing open the anchoring bolt covers with %I%...", "%U% starts forcing open the bolt covers on %T%.")

/obj/machinery/nuclearbomb/proc/sealant_cut_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start cutting apart the anchoring system's sealant with %I%...", "%U% starts cutting apart the anchoring system sealant on %T%.")

/obj/machinery/nuclearbomb/proc/bolts_unwrenched_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You begin unwrenching the anchoring bolts...", "%U% begins unwrenching the anchoring bolts on %T%.")

/obj/machinery/nuclearbomb/proc/lift_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You begin lifting the device off the anchors...", "%U% begins lifting %T% off of the anchors.")

/// Lifted off its anchors, the bomb can be moved.
/obj/machinery/nuclearbomb/proc/lifted_off(datum/act/op/A) as num
	set_anchored(FALSE)
	return OP_OK

// TGUI migration. attack_hand opens the main control view
// of NuclearBomb.tsx; nukehack_win switches to the wire-defusion view of
// the same window. All keypad/auth/timer/safety/anchor and wire/pulse
// actions are dispatched via tgui_act below.
/obj/machinery/nuclearbomb/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	if(extended)
		if(!ishuman(user))
			to_chat(user, span_warning("You don't have the dexterity to do this!"))
			return TRUE
		user.set_machine(src)
		set_wire_view(FALSE)
		tgui_interact(user)
	else if(deployable)
		if(removal_stage < 5)
			set_anchored(TRUE)
			visible_message(span_warning("With a steely snap, bolts slide out of [src] and anchor it to the flooring!"))
		else
			visible_message(span_warning("\The [src] makes a highly unpleasant crunching noise. It looks like the anchoring bolts have been cut."))
		if(!lighthack)
			flick("nuclearbombc", src)
			set_icon_state("nuclearbomb1")
		set_extended(1)
	return TRUE


CAPABILITIES(/obj/machinery/nuclearbomb)
	rolls(nameof(r_code), PROC_REF(roll_initial_code))
	rolls(nameof(light_wire), PROC_REF(roll_initial_light_wire))
	rolls(nameof(timing_wire), PROC_REF(roll_initial_timing_wire), from = nameof(light_wire))
	rolls(nameof(safety_wire), PROC_REF(roll_initial_safety_wire), from = list(nameof(light_wire), nameof(timing_wire)))
	setup(PROC_REF(seed_wire_states))
	started_work(step = PROC_REF(work_step), starts = PROC_REF(step_start_condition))
	interface("NuclearBomb", title = "Nuclear Fission Explosive")
	ui_shape(wire_view = bool(), lighthack = bool(), wires = list_of(row(name = schema_text(), cut = bool())), auth = bool(), yes_code = bool(), timing = bool(), safety = bool(), anchored = bool(), status_label = schema_text(), code_display = schema_text(), timeleft = num())
	op("auth", ui_act("auth"), then(PROC_REF(ui_act_auth)))
	op("type", ui_act("type", arg("key", schema_text(4096))), then(PROC_REF(ui_act_type)))
	op("time", ui_act("time", arg("delta", num())), then(PROC_REF(ui_act_time)))
	op("timer", ui_act("timer"), then(PROC_REF(ui_act_timer)))
	op("safety", ui_act("safety"), then(PROC_REF(ui_act_safety)))
	op("anchor", ui_act("anchor"), then(PROC_REF(ui_act_anchor)))
	op("wire", ui_act("wire", arg("wire", schema_text(4096))), then(PROC_REF(ui_act_wire)))
	op("pulse", ui_act("pulse", arg("wire", schema_text(4096))), then(PROC_REF(ui_act_pulse)))
	extend(TAG_UI, needs(req(PROC_REF(bomb_reachable), because = MSG(nuclearbomb/unreachable))))
	extend(TAG_UI, then(PROC_REF(ui_fingerprint), early = TRUE))
	// taking an anchored bomb off the floor: cut the bolt covers, force them open, cut the sealant, unwrench the bolts, lift it off
	stages(nameof(removal_stage),
		stage_step(0, 1, lit_welder(fuel = 5), label("Cut the bolt covers"), when(req_is(nameof(anchored), TRUE)), starts(PROC_REF(removal_started)), begins(PROC_REF(covers_cut_begins)), wait(4 SECONDS), says(MSG(nuclearbomb/covers_cut))),
		stage_step(1, 2, tool(TOOL_CROWBAR), label("Force the bolt covers open"), when(req_is(nameof(anchored), TRUE)), starts(PROC_REF(removal_started)), begins(PROC_REF(covers_forced_begins)), wait(1.5 SECONDS), says(MSG(nuclearbomb/covers_forced))),
		stage_step(2, 3, lit_welder(fuel = 5), label("Cut the anchoring sealant"), when(req_is(nameof(anchored), TRUE)), starts(PROC_REF(removal_started)), begins(PROC_REF(sealant_cut_begins)), wait(4 SECONDS), says(MSG(nuclearbomb/sealant_cut))),
		stage_step(3, 4, tool(TOOL_WRENCH), label("Unwrench the anchoring bolts"), when(req_is(nameof(anchored), TRUE)), starts(PROC_REF(removal_started)), begins(PROC_REF(bolts_unwrenched_begins)), wait(5 SECONDS), says(MSG(nuclearbomb/bolts_unwrenched))),
		stage_step(4, 5, tool(TOOL_CROWBAR), label("Lift it off the anchors"), when(req_is(nameof(anchored), TRUE)), starts(PROC_REF(removal_started)), begins(PROC_REF(lift_begins)), wait(8 SECONDS), says(MSG(nuclearbomb/lifted)), then(PROC_REF(lifted_off))))
	// the control panel: an authorised screwdriver unscrews it (the wires behind it are then reachable); any screwdriver screws it back on
	stages(nameof(opened),
		stage_step(0, 1, tool(TOOL_SCREWDRIVER), label("Unscrew the control panel"), needs(req(PROC_REF(panel_auth_refusal))), wait(0), then(PROC_REF(panel_opened)), key = "open_panel"),
		stage_step(1, 0, tool(TOOL_SCREWDRIVER), label("Screw the control panel on"), wait(0), then(PROC_REF(panel_closed)), key = "close_panel"))
	op("insert_disk", item(/obj/item/disk/nuclear), priority(OP_PRIORITY_DEFAULT - 1), label("Insert authentication disk"), when(req(PROC_REF(is_extended))), then(PROC_REF(interaction_insert_disk)))
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), ungated(), label("Use"), then(PROC_REF(interaction_use)))
	op("make_deployable", inputs(hand(), menu()), ungated(), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 1), label("Make Deployable"), needs(req_adjacent(), req_capable(), req(PROC_REF(actor_may_act)), req(PROC_REF(can_make_deployable))), then(PROC_REF(interaction_make_deployable)))
	op("use_wire_tools", any_of_tools(TOOL_WIRECUTTER, TOOL_MULTITOOL), priority(OP_PRIORITY_DEFAULT), wait(0), label("Wires"), then(PROC_REF(wire_tool_used)))
	ref_one(nameof(auth), /obj/item/disk/nuclear)

MSG_DEF_SELF(nuclearbomb/unreachable, "You can't work the bomb's panel.")
MSG_DEF(nuclearbomb/covers_cut, "You cut through the bolt cover.", "%U% cuts through the bolt covers on %T%.")
MSG_DEF(nuclearbomb/covers_forced, "You force open the bolt covers.", "%U% forces open the bolt covers on %T%.")
MSG_DEF(nuclearbomb/sealant_cut, "You cut apart the anchoring system's sealant.", "%U% cuts apart the anchoring system sealant on %T%.")
MSG_DEF(nuclearbomb/bolts_unwrenched, "You unwrench the anchoring bolts.", "%U% unwrenches the anchoring bolts on %T%.")
MSG_DEF(nuclearbomb/lifted, "You jam the crowbar under the nuclear device and lift it off its anchors. You can now move it!", "%U% crowbars %T% off of the anchors. It can now be moved.")

/// The panel answers someone who can move and act and stands next to the bomb (a remote link, an AI's, works it from anywhere).
/obj/machinery/nuclearbomb/proc/bomb_reachable(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	if(!user.canmove || user.stat || user.restrained())
		return MSG(nuclearbomb/unreachable)
	return (exterior_dist(src, user) <= 1 || (A.authority & AUTH_REMOTE_ACCESS)) ? null : MSG(nuclearbomb/unreachable)

/// Whoever presses a button leaves their prints on the bomb.
/obj/machinery/nuclearbomb/proc/ui_fingerprint(datum/act/op/A) as num
	add_fingerprint(A.actor)
	return OP_OK

/obj/machinery/nuclearbomb/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = num|text))|num|text) */ = list()
	data["wire_view"] = !!wire_view
	data["lighthack"] = !!lighthack
	var/list/wires_out /*: list(list(text = num|text)) */ = list()
	for(var/wire in wires_list)
		wires_out += list(list(
			"name" = wire,
			"cut" = !!LAZYACCESS(wires_list, wire),
		))
	data["wires"] = wires_out
	data["auth"] = !!auth()
	data["yes_code"] = !!yes_code
	data["timing"] = !!timing
	data["safety"] = !!safety
	data["anchored"] = !!anchored
	var/safe_label = safety ? "Safe" : "Engaged"
	var/status
	if(auth())
		if(yes_code)
			status = "[timing ? "Func/Set" : "Functional"]-[safe_label]"
		else
			status = "Auth. S2-[safe_label]"
	else if(timing)
		status = "Set-[safe_label]"
	else
		status = "Auth. S1-[safe_label]"
	data["status_label"] = status
	var/display
	if(!auth())
		display = "AUTH"
	else if(yes_code)
		display = "*****"
	else
		display = code || ""
	data["code_display"] = display
	data["timeleft"] = timeleft
	return data


/obj/machinery/nuclearbomb/proc/ui_act_auth(datum/act/op/A) as num
	var/mob/user = A.actor
	if(auth())
		auth().forceMove(src.loc)
		set_yes_code(0)
		rel_clear(src, nameof(/obj/machinery/nuclearbomb::auth))
	else
		var/obj/item/I = user.get_active_hand()
		if(istype(I, /obj/item/disk/nuclear))
			insert_auth_disk(user, I)
	return TRUE

/obj/machinery/nuclearbomb/proc/ui_act_type(datum/act/op/A, raw_key) as num
	if(!auth())
		return TRUE
	var/key = raw_key
	if(key == "E")
		if(code == r_code)
			set_yes_code(1)
			set_code(null)
		else
			set_code("ERROR")
	else if(key == "R")
		set_yes_code(0)
		set_code(null)
	else
		set_code("[code][key]")
		if(length(code) > 5)
			set_code("ERROR")
	return TRUE

/obj/machinery/nuclearbomb/proc/ui_act_time(datum/act/op/A, raw_delta as num) as num
	if(!auth() || !yes_code)
		return TRUE
	var/delta = raw_delta
	set_timeleft(timeleft + delta)
	set_timeleft(min(max(round(timeleft), 60), 600))
	return TRUE

/obj/machinery/nuclearbomb/proc/ui_act_timer(datum/act/op/A) as num
	if(!auth() || !yes_code || timing == -1.0 || safety) // the window greys the button while the safety is on
		return TRUE
	set_timing(!timing)
	if(timing)
		if(!lighthack)
			set_icon_state("nuclearbomb2")
		if(!safety)
			GLOB.bomb_set = 1
			set_security_level("delta")
		else
			GLOB.bomb_set = 0
			set_security_level("red")
	else
		GLOB.bomb_set = 0
		set_security_level("red")
		if(!lighthack)
			set_icon_state("nuclearbomb1")
	return TRUE

/obj/machinery/nuclearbomb/proc/ui_act_safety(datum/act/op/A) as num
	if(!auth() || !yes_code)
		return TRUE
	set_safety(!safety)
	if(safety)
		set_timing(0)
		GLOB.bomb_set = 0
		set_security_level("red")
	return TRUE

/obj/machinery/nuclearbomb/proc/ui_act_anchor(datum/act/op/A) as num
	if(!auth() || !yes_code)
		return TRUE
	if(removal_stage == 5)
		set_anchored(FALSE)
		visible_message(span_warning("\The [src] makes a highly unpleasant crunching noise. It looks like the anchoring bolts have been cut."))
		return TRUE
	set_anchored(!anchored)
	if(anchored)
		visible_message(span_warning("With a steely snap, bolts slide out of [src] and anchor it to the flooring."))
	else
		visible_message(span_warning("The anchoring bolts slide back into the depths of [src]."))
	return TRUE

/obj/machinery/nuclearbomb/proc/ui_act_wire(datum/act/op/A, raw_wire) as num
	var/mob/user = A.actor
	var/wire = raw_wire
	if(!(wire in wires_list))
		return TRUE
	var/obj/item/I = user.get_active_hand()
	if(!I?.has_tool_quality(TOOL_WIRECUTTER))
		to_chat(user, "You need wirecutters!")
		return TRUE
	set_wires_list_at(wire, !LAZYACCESS(wires_list, wire))
	if(safety_wire == wire && timing)
		explode()
	if(timing_wire == wire)
		if(!lighthack && icon_state == "nuclearbomb2")
			set_icon_state("nuclearbomb1")
		set_timing(0)
		GLOB.bomb_set = 0
		set_security_level("red")
	if(light_wire == wire)
		set_lighthack(!lighthack)
	return TRUE

/obj/machinery/nuclearbomb/proc/ui_act_pulse(datum/act/op/A, raw_wire) as num
	var/mob/user = A.actor
	var/wire = raw_wire
	if(!(wire in wires_list))
		return TRUE
	var/obj/item/hand_item = user.get_active_hand()
	if(!hand_item?.has_tool_quality(TOOL_MULTITOOL))
		to_chat(user, "You need a multitool!")
		return TRUE
	if(LAZYACCESS(wires_list, wire))
		to_chat(user, "You can't pulse a cut wire.")
		return TRUE
	if(light_wire == wire)
		toggle_lighthack()
		after(src, 10 SECONDS, PROC_REF(toggle_lighthack), key = "nuke_lighthack")
	if(timing_wire == wire && timing)
		explode()
	if(safety_wire == wire)
		toggle_safety()
		after(src, 10 SECONDS, PROC_REF(toggle_safety), key = "nuke_safety")
		if(safety == 1)
			visible_message(span_notice("The [src] quiets down."))
			if(!lighthack && icon_state == "nuclearbomb2")
				set_icon_state("nuclearbomb1")
		else
			visible_message(span_notice("The [src] emits a quiet whirling noise!"))
	return TRUE

/obj/machinery/nuclearbomb/proc/nukehack_win(mob/user as mob) as null
	// wire-defusion view of the same TGUI window. Setting wire_view
	// before re-opening swaps the React-side view.
	set_wire_view(TRUE)
	tgui_interact(user)

/// Requirement: only something with hands can adjust the panels.
/obj/machinery/nuclearbomb/proc/can_make_deployable(datum/act/op/A) as text
	var/mob/user = A.actor
	if(!read_once(user.canmove) || user.stat || user.restrained())
		return null // the effect declines silently
	if(!ishuman(user))
		return "you don't have the dexterity to do this"
	return null

/obj/machinery/nuclearbomb/proc/interaction_make_deployable(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user.canmove || user.stat || user.restrained())
		return TRUE
	if(deployable)
		to_chat(user, span_warning("You close several panels to make [src] undeployable."))
		deployable = 0
	else
		to_chat(user, span_warning("You adjust some panels to make [src] deployable."))
		deployable = 1
	return TRUE

#define NUKERANGE 80
/obj/machinery/nuclearbomb/proc/explode() as null
	if(safety)
		set_timing(0)
		return
	set_timing(-1.0)
	set_yes_code(0)
	set_safety(1)
	if(!lighthack)
		set_icon_state("nuclearbomb3")
	world << sound('sound/machines/Alarm.ogg') // The nuclear alarm is audible world-wide.
	if(SSticker && ticker_mode())
		ticker_mode().explosion_in_progress = 1
	after(src, 10 SECONDS, PROC_REF(detonate))

/// Ten seconds after the alarm: the blast, the cinematic and the round outcome.
/obj/machinery/nuclearbomb/proc/detonate() as null

	var/off_station = 0
	var/turf/bomb_location = get_turf(src)
	if(bomb_location && (bomb_location.z in using_map.station_levels))
		if((bomb_location.x < (128-NUKERANGE)) || (bomb_location.x > (128+NUKERANGE)) || (bomb_location.y < (128-NUKERANGE)) || (bomb_location.y > (128+NUKERANGE)))
			off_station = 1
	else
		off_station = 2

	if(SSticker)
		if(ticker_mode() && ticker_mode().name == "Mercenary")
			var/obj/machinery/computer/shuttle_control/multi/syndicate/syndie_location = locate(/obj/machinery/computer/shuttle_control/multi/syndicate)
			if(syndie_location)
				ticker_mode():syndies_didnt_escape = (syndie_location.z > 1 ? 0 : 1)	//muskets will make me change this, but it will do for now
			ticker_mode():nuke_off_station = off_station

		var/datum/cinematic/cinematic_type /*: path /datum/cinematic */
		switch(off_station)
			if(0)
				cinematic_type = ticker_mode().name == "mercenary" ? /datum/cinematic/nuke/ops_victory : /datum/cinematic/nuke/self_destruct
			if(1)
				cinematic_type = ticker_mode().name == "mercenary" ? /datum/cinematic/nuke/ops_miss : /datum/cinematic/nuke/self_destruct_miss
			if(2)
				cinematic_type = /datum/cinematic/nuke/far_explosion
		play_cinematic(cinematic_type)
		// The rest happens at the blast, once the intro has played (it slept through it before S10b).
		after(null, initial(cinematic_type.intro_time), GLOBAL_PROC_REF(nuke_blast_aftermath), with = list(off_station, ticker_mode().name == "mercenary"))

/// A nuke's blast, after its cinematic's intro: kills the station for a self-destruct hit,
/// then settles the round.
/proc/nuke_blast_aftermath(off_station, mercenary) as null
	if(off_station == 0 && !mercenary)
		// FIXME: Probably a better way
		for(var/mob/living/M in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
			switch(M.z)
				if(0)	//inside a crate or something
					var/turf/T = get_turf(M)
					if(T && (T.z in using_map.station_levels))				//we don't use M.death(0) because it calls a for(/mob) loop and
						M.set_stat(DEAD)
				if(1)	//on a z-level 1 turf.
					M.set_stat(DEAD)

	if(ticker_mode())
		ticker_mode().explosion_in_progress = 0
		to_chat(world, span_boldannounce("The station was destoyed by the nuclear blast!"))

		ticker_mode().station_was_nuked = (off_station<2)	//offstation==1 is a draw. the station becomes irradiated and needs to be evacuated.
														//kinda shit but I couldn't  get permission to do what I wanted to do.

		if(!ticker_mode().check_finished())//If the mode does not deal with the nuke going off so just reboot because everyone is stuck as is
			to_chat(world, span_boldannounce("Resetting in 30 seconds!"))

			feedback_set_details("end_error","nuke - unhandled ending")

			if(GLOB.blackbox)
				GLOB.blackbox.save_all_data_to_sql()
			after(null, 30 SECONDS, GLOBAL_PROC_REF(nuke_reboot))

/proc/nuke_reboot() as null
	log_game("Rebooting due to nuclear detonation")
	world.Reboot()

#undef NUKERANGE

REGISTRY_MEMBERSHIP(/obj/item/disk/nuclear, REGISTRY_NUKE_DISKS)

// the last disk respawns at a blob start.
/obj/item/disk/nuclear/on_destroy(force as num)
	if(!REGISTRY_COUNT(REGISTRY_NUKE_DISKS) && GLOB.blobstart.len > 0)
		var/obj/D = new /obj/item/disk/nuclear(pick(GLOB.blobstart))
		message_admins("[src], the last authentication disk, has been destroyed. Spawning [D] at ([D.x], [D.y], [D.z]).")
		log_game("[src], the last authentication disk, has been destroyed. Spawning [D] at ([D.x], [D.y], [D.z]).")
	..()

/obj/item/disk/nuclear/touch_map_edge()
	spent(src)

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/nuclearbomb/step_start_condition()
	return timing

/obj/machinery/nuclearbomb/proc/toggle_lighthack() as null
	set_lighthack(!lighthack)

/obj/machinery/nuclearbomb/proc/toggle_safety() as null
	set_safety(!safety)

/// auth (a relation view: it reads null once the target is deleted).
/obj/machinery/nuclearbomb/proc/auth() as /obj/item/disk/nuclear
	return auth

/obj/machinery/nuclearbomb/proc/actor_may_act(datum/act/op/A) as text
	var/mob/actor = A.actor
	READS_FROM(actor)
	if(!isliving(actor) || actor.incapacitated())
		return "you can't do that right now"
	return null
