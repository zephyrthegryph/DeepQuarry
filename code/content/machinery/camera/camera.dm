
/obj/machinery/camera
	name = "security camera"
	desc = "It's used to monitor rooms."
	icon = 'icons/obj/monitors_vr.dmi' // New Icons
	icon_state = "camera"
	use_power = USE_POWER_ACTIVE
	plane = MOB_PLANE
	layer = BELOW_MOB_LAYER
	max_integrity = 80

	var/list/network = list(NETWORK_DEFAULT) /* ALLOW(instance_list): d: replaced per instance at runtime (26 assignments) */ //: list(text)
	var/c_tag = null //: text|null
	var/status = 1 as num
	anchored = TRUE
	var/invuln = 0 as num
	var/bugged = 0 as num
	var/obj/item/camera_assembly/assembly = null

	var/toughness = 5 as num //sorta fragile

	//OTHER

	var/view_range = 7 as num
	var/short_range = 2 as num

	var/light_disabled = 0 as num
	var/in_use_lights = 0 as num // TO BE IMPLEMENTED - LIES.
	var/alarm_on = 0 as num

	var/on_open_network = 0 as num
	var/always_visible = FALSE as num //Visable from any map, good for entertainment network cameras

	COOLDOWN_DECLARE(affected_by_emp_until)
	/// The deadline the `camera_timer_token` timer slot was last set for (next_camera_deadline()).
	var/tmp/camera_timer_at = 0 as num

	var/client_huds = null //: list(/atom/movable/screen)|null

MSG_DEF_SELF(camera/nonfunctional, "camera non-functional")
MSG_DEF_SELF(camera/needs_item, "needs an item")
MSG_DEF_SELF(camera/needs_bug, "needs a camera bug")
MSG_DEF_SELF(camera/not_possible, "not possible right now")

CAPABILITIES(/obj/machinery/camera)
	configure(atom_rules(integrity_failure = 0.5))
	on_notice(/datum/notice/machinery_broken, then(PROC_REF(camera_broken)))
	setup(PROC_REF(validate_network))
	configure(atom_shielding(deflection = 5))
	setup(PROC_REF(install_viewer_hud))
	setup(PROC_REF(configure_initial_upgrades))
	rolls(nameof(c_tag), PROC_REF(roll_c_tag))
	ref_many(nameof(motionTargets), /mob)
	ref_many(nameof(client_huds), /atom/movable/screen)
	on_notice(/datum/notice/machinery_power_lost, then(PROC_REF(on_power_signal)))
	on_notice(/datum/notice/machinery_power_restored, then(PROC_REF(on_power_signal)))
	configure(uses_power(idle = 5, active = 10))
	op("camera_shred", inputs(hand(), menu()), ungated(), priority(OP_PRIORITY_DEFAULT - 1), hostile(), label("Slash"), when(any_of(req_on_origin(ORIGIN_MENU), req(PROC_REF(actor_can_shred)))), needs(req_on_origin(ORIGIN_MENU, req(PROC_REF(actor_can_shred), because = MSG(camera/not_possible))), req_adjacent(), req_capable()), then(PROC_REF(interaction_shred)))
	op("camera_update_coverage", inputs(item(/obj/item), menu()), needs(req(/obj/item, because = MSG(camera/needs_item)), req_adjacent(), req_capable()), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_update_coverage)))
	op("camera_paper_show", inputs(item(/obj/item/paper), item(/obj/item/pda)), priority(OP_PRIORITY_DEFAULT - 2), label("Show to camera"), when(req(PROC_REF(paper_show_meant))), then(PROC_REF(interaction_show_paper)))
	op("camera_bug_toggle", inputs(item(/obj/item/camera_bug), menu()), priority(OP_PRIORITY_DEFAULT - 3), label("Bug camera"), needs(req(/obj/item/camera_bug, because = MSG(camera/needs_bug)), req_adjacent(), req_capable(), req(PROC_REF(camera_can_use), because = MSG(camera/nonfunctional))), then(PROC_REF(interaction_toggle_bug)))
	op("camera_bash", inputs(item(/obj/item), menu()), priority(OP_PRIORITY_DEFAULT - 4), hostile(), label("Attack"), when(any_of(req_on_origin(ORIGIN_MENU), req(PROC_REF(held_is_bashing)))), needs(req(/obj/item, because = MSG(camera/needs_item)), req_adjacent(), req_capable(), req_on_origin(ORIGIN_MENU, req(PROC_REF(held_is_bashing), because = MSG(camera/not_possible)))), then(PROC_REF(interaction_bash)))
	op("camera_silicon_look", remote(), priority(OP_PRIORITY_DEFAULT - 1), label("Look through"), then(PROC_REF(camera_silicon_look)))
	extend(/datum/act/hit/generic, instead(then(PROC_REF(smashed_by))))
	owns_one(nameof(assembly), /obj/item/camera_assembly, starts = /obj/item/camera_assembly, starts_set = list("state" = 4)) // a built camera's assembly is fully wired
	extend(/datum/act/hit/emp, instead(then(PROC_REF(camera_emp))))
	space(SPACE_PANEL, door = nameof(panel_open))
	wires(name = "Camera", count = 6, randomize = TRUE, tools = FALSE, status_lines = PROC_REF(wire_lights))
	on_wire(WIRE_FOCUS, cut = PROC_REF(focus_wire_cut), pulse = PROC_REF(focus_wire_pulsed))
	on_wire(WIRE_MAIN_POWER1, cut = PROC_REF(power_wire_cut))
	on_wire(WIRE_CAM_LIGHT, cut = PROC_REF(light_wire_cut), pulse = PROC_REF(light_wire_pulsed))
	on_wire(WIRE_CAM_ALARM, cut = PROC_REF(alarm_wire_cut), pulse = PROC_REF(alarm_wire_pulsed))
	op("use_welder", lit_welder(fuel = 0), priority(OP_PRIORITY_DEFAULT), when_proc(PROC_REF(weld_available)), claims(), begins(PROC_REF(weld_start_message)), starts(PROC_REF(weld_started)), wait(PROC_REF(weld_duration)), then(PROC_REF(welder_used)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(screwdriver_used)))
	op("use_wire_tools", any_of_tools(TOOL_WIRECUTTER, TOOL_MULTITOOL), when(req_actor_kind(/mob/living/silicon/ai, not = TRUE)), priority(OP_PRIORITY_DEFAULT), wait(0), label("Wires"), then(PROC_REF(wire_tool_used)))
	op("ai_wire_tools", any_of_tools(TOOL_WIRECUTTER, TOOL_MULTITOOL), when(req_actor_kind(/mob/living/silicon/ai)), priority(OP_PRIORITY_DEFAULT), wait(0), label("Wires"), then(PROC_REF(ai_wire_tool_used)))
	ref_one(nameof(area_motion))

TYPE_TABLE_DECLARE_AS(/obj/machinery/camera, camera_initial_emp_proof, as num, FALSE)
TYPE_TABLE_DECLARE_AS(/obj/machinery/camera, camera_initial_xray, as num, FALSE)
TYPE_TABLE_DECLARE_AS(/obj/machinery/camera, camera_initial_motion, as num, FALSE)

/// A bomb-proof camera, and a network list checked and shared with the cameras of the same network set (a setup() hook, once its init chain has returned).
/obj/machinery/camera/proc/validate_network() as null
	if(invuln)
		resistance_flags |= BOMB_PROOF

	if(!src.network || src.network.len < 1)
		if(loc)
			log_world("## ERROR [src.name] in [get_area(src)] (x:[src.x] y:[src.y] z:[src.z] has errored. [src.network?"Empty network list":"Null network list"]")
		else
			log_world("## ERROR [src.name] in [get_area(src)]has errored. [src.network?"Empty network list":"Null network list"]")
		ASSERT(src.network)
		ASSERT(src.network.len > 0)
	network = camera_network_intern(network)

/// Configure the mapped facing and installed camera upgrades after initialization.
/obj/machinery/camera/proc/configure_initial_upgrades() as null
	if (dir == NORTH)
		set_layer(ABOVE_MOB_LAYER)

	if(TYPE_TABLE_GET(src, camera_initial_emp_proof))
		upgradeEmpProof()
	if(TYPE_TABLE_GET(src, camera_initial_xray))
		upgradeXRay()
	if(TYPE_TABLE_GET(src, camera_initial_motion))
		upgradeMotion()

/// A camera the map left untagged is tagged after its area and a random number (mapping with cameras is easier).
/obj/machinery/camera/proc/roll_c_tag(datum/roller/R) as text
	var/area/A = get_area(src)
	return "[A ? A.name : "Unknown"] #[R.number(111, 999)]"

/// Cameras with the same network set share one list. Shared lists are
/// read-only: camera procs replace `network` rather than mutate it.
/proc/camera_network_intern(list/networks /*: list(text) */) as /list /*returns: list(text)*/
	var/static/list/interned = list()
	var/key = jointext(networks, "|")
	var/list/shared = interned[key]
	if(!shared)
		shared = networks.Copy()
		interned[key] = shared
	return shared


// alarm handlers release it, motion sensing stops and viewers are kicked out.
/obj/machinery/camera/on_destroy(force as num)
	for(var/datum/alarm_handler/handler as anything in all_alarm_handlers())
		handler.release_atom(src)
	if(isMotion())
		unsense_proximity(callback = TYPE_PROC_REF(/atom,HasProximity))
	deactivate(null, 0)
	..()

// A camera sleeps on one after() timer for its earliest deadline (EMP recovery, the motion alarm
// delay) and on signals from the mobs it tracks; it never polls.

/// The earliest pending deadline (world.time), or 0 for none.
/obj/machinery/camera/proc/next_camera_deadline() as num
	. = 0
	if(affected_by_emp_until > 0)
		. = affected_by_emp_until
	// The motion alarm waits for power (power_change() reschedules).
	if(detectTime > 0 && !(power_lost() || emp_held()))
		var/alarm_at = detectTime + alarm_delay + 1
		if(!. || alarm_at < .)
			. = alarm_at

/obj/machinery/camera/proc/schedule_camera_timer() as null
	var/deadline = next_camera_deadline()
	if(deadline == camera_timer_at && (after_pending(src, "camera_timer_token") || !deadline))
		return
	if(after_pending(src, "camera_timer_token"))
		cancel_after(src, "camera_timer_token")
	camera_timer_at = deadline
	if(deadline)
		sleep_audit_join(src)
		after(src, max(deadline - world.time, 0), PROC_REF(camera_timer_fired), key = "camera_timer_token")

/obj/machinery/camera/proc/camera_timer_fired() as null
	camera_timer_at = 0
	if(affected_by_emp_until && COOLDOWN_LAPSED(src, affected_by_emp_until))
		affected_by_emp_until = 0
		release(src, STAT_OPERABLE, SRC_EMP)
		cancelCameraAlarm()
		update_coverage()
	check_motion_alarm()
	schedule_camera_timer()

/obj/machinery/camera/sleep_violation()
	var/deadline = next_camera_deadline()
	if(deadline && (!after_pending(src, "camera_timer_token") || camera_timer_at > deadline))
		return "deadline [deadline] (now [world.time]) has no timer"
	return null

/// The area's channel change reaches cameras as the machinery power events.
/obj/machinery/camera/proc/on_power_signal(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	schedule_camera_timer()

/// An EMP may knock the camera out (camera_disrupt()).
/obj/machinery/camera/proc/camera_emp(datum/act/hit/emp/A) as text
	var/datum/damage_packet/packet = A.packet
	if(prob(100/packet.severity))
		camera_disrupt(packet.severity)
	return HOOK_DECLINE

/// Knocks the camera out for 90 seconds / severity (EMPs, laser pointers). EMP-proof cameras shrug it off.
/obj/machinery/camera/proc/camera_disrupt(severity as num) as null
	if(isEmpProof())
		return
	if(!affected_by_emp_until || COOLDOWN_LAPSED(src, affected_by_emp_until))
		affected_by_emp_until = max(affected_by_emp_until, world.time + (90 SECONDS / severity))
		hold(src, STAT_OPERABLE, FALSE, SRC_EMP, max(affected_by_emp_until - world.time, 1))
		set_glow(src, GLOW(0, null, null))
		triggerCameraAlarm()
		update_coverage()
		schedule_camera_timer()

/obj/machinery/camera/blob_act(obj/structure/blob/B)
	if((broken_now()) || (resistance_flags & BOMB_PROOF))
		return
	deal_damage(DAMAGE_BLUNT, max_integrity * (1 - atom_rules_of(src).integrity_failure) + DAMAGE_PRECISION, source = B)

/obj/machinery/camera/hitby(atom/movable/source, datum/thrownthing/throwingdatum)
	..()
	if (!isobj(source))
		return
	var/obj/item/O = source
	if(thrown_of(O).force >= src.toughness)
		visible_message(span_boldwarning("[src] was hit by [O]."))

/obj/machinery/camera/proc/setViewRange(num = 7 as num) as null
	src.view_range = num
	GLOB.cameranet.updateVisibility(src, 0)

/// Old attackby's unconditional first line, before any branch was tested. Always
/// runs first and declines, so the branches below (and the base attackby) still see it.
/obj/machinery/camera/proc/interaction_update_coverage(datum/act/op/A) as num
	update_coverage()
	return OP_DECLINE

/// Old attackby: hold a paper or PDA up to the camera.
/// Old attackby: bug or unbug the camera.
/obj/machinery/camera/proc/camera_can_use(datum/act/op/A) /*returns: path*/
	if(can_use())
		return null
	return /datum/msg/req_failed

/// Old attackby: bashing the camera with a damaging item.
/// Old attack_hand (never called ..()): a human who can shred slashes the camera.
/obj/machinery/camera/proc/actor_can_shred(datum/act/op/A) /*returns: path*/
	var/mob/actor = A.actor
	if(!ishuman(actor))
		return /datum/msg/req_failed
	var/mob/living/carbon/human/human_actor = actor
	if(read_once(human_actor.species.can_shred(human_actor, FALSE, 11)))
		return null
	return /datum/msg/req_failed

/obj/machinery/camera/proc/interaction_shred(datum/act/op/A) as num
	var/mob/user = A.actor
	set_status(0)
	user.do_attack_animation(src)
	user.setClickCooldown(user.get_attack_speed())
	act_message(user, src, others = span_warning("%U% slashes at %T%!"))
	play_sfx(src, SFX_WEAPONS_SLASH, 2)
	add_hiddenprint(user)
	deal_damage(DAMAGE_SHARP, max_integrity * (1 - atom_rules_of(src).integrity_failure) + DAMAGE_PRECISION, source = user, attacker = user)
	return OP_OK

/// A simple mob's (or a xeno's) generic hit on it, taken over (the hit/generic action): HOOK_DECLINE lets the default generic attack land.
/obj/machinery/camera/proc/smashed_by(datum/act/hit/generic/A) as num
	var/mob/user = A.attacker
	if(isanimal(user))
		var/mob/living/simple_mob/S = user
		set_status(0)
		S.do_attack_animation(src)
		S.setClickCooldown(user.get_attack_speed())
		act_message(user, src, others = span_warning("%U% [pick(S.attacktext)] %T%!"))
		playsound(src, S.attack_sound, 100, 1)
		add_hiddenprint(user)
		deal_damage(DAMAGE_BLUNT, max_integrity * (1 - atom_rules_of(src).integrity_failure) + DAMAGE_PRECISION, source = user, attacker = user)
		return OP_OK
	return OP_OK

/obj/machinery/camera/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	update_coverage()
	set_panel_open(!panel_open)
	act_message(user, null, MSG_SELF(span_notice("You screw the camera's panel [panel_open ? "open" : "closed"].")), \
		MSG_OTHERS(span_warning("%U% screws the camera's panel [panel_open ? "open" : "closed"]!")))
	playsound(src, sounds_of(tool).use, 50, TRUE)
	return OP_OK

/// The wirecutters or a multitool: the coverage is refreshed, and behind the open panel the wires' window opens.
/obj/machinery/camera/proc/wire_tool_used(datum/act/op/A) as num
	update_coverage()
	if(!panel_open)
		return OP_OK
	if(broken_now())
		to_chat(A.actor, span_warning("\The [src] is broken."))
		return OP_OK
	wires_open(src, A.actor)
	return OP_OK

/// An AI's virtual tool refreshes coverage, but never opens the physical wires panel.
/obj/machinery/camera/proc/ai_wire_tool_used(datum/act/op/A) as num
	update_coverage()
	return OP_OK

/obj/machinery/camera/proc/weld_available(datum/act/op/A) as num
	return broken_now() || wires_all_cut(src)

/obj/machinery/camera/proc/weld_start_message(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start to weld [src]..")

/obj/machinery/camera/proc/weld_started(datum/act/op/A) as num
	update_coverage()
	var/obj/item/W = A.held_provider()
	var/obj/item/weldingtool/welder = W.get_welder()
	welder.eyecheck(A.actor)
	if(sounds_of(W).use)
		play_sfx(src, sounds_of(W).use, volume = 50, vary = TRUE)
	return OP_OK

/obj/machinery/camera/proc/weld_duration(datum/act/op/A) as num
	var/obj/item/W = A.held_provider()
	return 10 SECONDS * tooling_of(W).speed * tool_skill_factor(A.actor, TOOL_WELDER)

/obj/machinery/camera/proc/welder_used(datum/act/op/A) as num
	welded_off(A.actor, A.held)
	return OP_OK

/obj/machinery/camera/proc/welded_off(mob/user, obj/item/tool) as num
	if(assembly)
		assembly.forceMove(loc)
		assembly.set_anchored(TRUE)
		assembly.camera_name = c_tag
		assembly.camera_network = english_list(network, NETWORK_DEFAULT, ",", ",")
		assembly.set_dir(dir)
		if(broken_now())
			assembly.set_state(2)
			to_chat(user, span_notice("You repaired \the [src] frame."))
		else
			assembly.set_state(1)
			to_chat(user, span_notice("You cut \the [src] free from the wall."))
			new /obj/item/stack/cable_coil(loc, 2)
		rel_take(src, nameof(assembly))
	spent(src, user)
	return ITEM_INTERACT_SUCCESS

/obj/machinery/camera/proc/interaction_show_paper(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	update_coverage()
	var/mob/living/U = user
	var/obj/item/paper/X = null
	var/obj/item/pda/P = null

	var/itemname = ""
	var/info = ""
	if(istype(W, /obj/item/paper))
		X = W
		itemname = X.name
		info = X.info
	else
		P = W
		itemname = P.name
		var/datum/data/pda/app/notekeeper/N = P.find_program(/datum/data/pda/app/notekeeper)
		if(N)
			info = N.notehtml
	to_chat(U, "You hold \a [itemname] up to the camera ...")
	for(var/mob/living/silicon/ai/O in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
		if(!O.client)
			continue
		if(U.name == "Unknown")
			to_chat(O, span_infoplain(span_bold("[U]") + " holds \a [itemname] up to one of your cameras ..."))
		else
			to_chat(O, span_infoplain(span_bold("<a href='byond://?src=[REF(O)];track2=[REF(O)];track=[REF(U)];trackname=[U.name]'>[U]</a>") + " holds \a [itemname] up to one of your cameras ..."))

		// structured TGUI AdminReport.
		admin_report_html(O, itemname, "<TT>[info]</TT>")
	return OP_OK

/obj/machinery/camera/proc/paper_show_meant(datum/act/op/A) /*returns: path*/
	if(can_use() && isliving(A.actor))
		return null
	return /datum/msg/req_failed

/obj/machinery/camera/proc/interaction_toggle_bug(datum/act/op/A) as num
	var/mob/user = A.actor
	update_coverage()
	if(src.bugged)
		to_chat(user, span_notice("Camera bug removed."))
		src.bugged = 0
	else
		to_chat(user, span_notice("Camera bugged."))
		src.bugged = 1
	return OP_OK

/obj/machinery/camera/proc/interaction_bash(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	update_coverage()
	user.setClickCooldown(user.get_attack_speed(W))
	if (combat_of(W).force >= src.toughness)
		user.do_attack_animation(src)
		act_message(src, user, others = span_boldwarning("%U% has been [LAZYLEN(combat_of(W).attack_verbs) ? pick(combat_of(W).attack_verbs) : "attacked"] with [W] by %T%!"))
		if (sounds_of(W).hit)
			playsound(src, sounds_of(W).hit, 50, 1, -1)
	receive_weapon_hit(W, user, silent = FALSE)
	return OP_OK

/obj/machinery/camera/proc/held_is_bashing(datum/act/op/A) /*returns: path*/
	var/obj/item/held = A.held
	if(read_once(held?.obj_damage_type()))
		return null
	return /datum/msg/req_failed

/obj/machinery/camera/proc/deactivate(user as mob, choice = 1 as num) as null
	// The only way for AI to reactivate cameras are malf abilities, this gives them different messages.
	if(isAI(user))
		user = null

	if(choice != 1)
		return

	set_status(!src.status)
	if (!(src.status))
		if(user)
			act_message(user, src, others = span_notice(" %U% has deactivated %T%!"))
			add_hiddenprint(user)
		else
			visible_message(span_notice(" [src] clicks and shuts down. "))
		play_sfx(src, SFX_ITEMS_WIRECUTTER)
		set_icon_state("[initial(icon_state)]1")
	else
		if(user)
			act_message(user, src, others = span_notice(" %U% has reactivated %T%!"))
			add_hiddenprint(user)
		else
			visible_message(span_notice(" [src] clicks and reactivates itself. "))
		play_sfx(src, SFX_ITEMS_WIRECUTTER)
		set_icon_state(initial(icon_state))

/obj/machinery/camera/proc/camera_broken(datum/act/A) as null
	wires_cut_all(src)

	triggerCameraAlarm()
	update_coverage()

	//sparks
	fx_sparks(loc, 5, FALSE)
	play_sfx(src, SFX_SPARKS)

/obj/machinery/camera/atom_fix()
	. = ..()
	if(!.)
		return
	wires_mend_all(src)
	cancelCameraAlarm()
	update_coverage()

SETTER(/obj/machinery/camera, status)
/obj/machinery/camera/proc/set_status(newstatus as num) as null
	if (status != newstatus)
		status = newstatus
		tracked_changed(src, nameof(status))
		update_coverage()

/// The look (the draw sweep: from its template).
/obj/machinery/camera/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][appearance_suffix()]")

/// "1" when off or broken, "emp" while EMP-ed, else nothing.
/obj/machinery/camera/proc/appearance_suffix() as text
	if(!status || broken_now())
		return "1"
	if(emp_held())
		return "emp"
	return ""

/obj/machinery/camera/proc/triggerCameraAlarm(duration = 0 as num) as null
	alarm_on = 1
	GLOB.camera_alarm.triggerAlarm(loc, src, duration)

/obj/machinery/camera/proc/cancelCameraAlarm() as null
	if(wire_is_cut(src, WIRE_CAM_ALARM))
		return

	alarm_on = 0
	GLOB.camera_alarm.clearAlarm(loc, src)

//if false, then the camera is listed as DEACTIVATED and cannot be used
/obj/machinery/camera/proc/can_use() as num
	if(!status)
		return 0
	if((emp_held() || broken_now()))
		return 0
	return 1

/obj/machinery/camera/proc/can_see() as /list /*returns: list(/atom)*/
	var/list/see /*: list(/atom) */ = null
	var/turf/pos = get_turf(src)
	if(!pos)
		return list()

	if(isXRay())
		see = exterior_range(view_range, pos) // through an exterior page seam (range() with no live route; hear() below is seam-aware already)
	else
		see = hear(view_range, pos)
	return see

/atom/proc/auto_turn() as null
	//Automatically turns based on nearby walls.
	var/turf/simulated/wall/T = null
	for(var/i = 1, i <= 8, i += i)
		T = get_ranged_target_turf(src, i, 1)
		if(istype(T))
			//If someone knows a better way to do this, let me know. -Giacom
			switch(i)
				if(NORTH)
					set_dir(SOUTH)
				if(SOUTH)
					set_dir(NORTH)
				if(WEST)
					set_dir(EAST)
				if(EAST)
					set_dir(WEST)
			break

//Return a working camera that can see a given mob
//or null if none
/proc/near_range_camera(mob/M) as /obj/machinery/camera

	for(var/obj/machinery/camera/C in exterior_range(4, M))
		if(C.can_use())	// check if camera disabled
			return C

	return null

/obj/machinery/camera/proc/add_network(network_name as text) as null
	add_networks(list(network_name))

/obj/machinery/camera/proc/remove_network(network_name as text) as null
	remove_networks(list(network_name))

/obj/machinery/camera/proc/add_networks(list/networks /*: list(text) */) as null
	var/network_added
	network_added = 0
	for(var/network_name in networks)
		if(!(network_name in src.network))
			network = network + network_name
			network_added = 1

	if(network_added)
		update_coverage(1)

/obj/machinery/camera/proc/remove_networks(list/networks /*: list(text) */) as null
	var/network_removed
	network_removed = 0
	for(var/network_name in networks)
		if(network_name in src.network)
			network = network - network_name
			network_removed = 1

	if(network_removed)
		update_coverage(1)

/obj/machinery/camera/proc/replace_networks(list/networks /*: list(text) */) as null
	if(networks.len != network.len)
		network = networks
		update_coverage(1)
		return

	for(var/new_network in networks)
		if(!(new_network in network))
			network = networks
			update_coverage(1)
			return

/obj/machinery/camera/proc/clear_all_networks() as null
	if(network.len)
		network = list()
		update_coverage(1)

/obj/machinery/camera/proc/tgui_structure() as /list /*returns: list(text = null|num|text)*/
	var/cam[0]
	cam["name"] = sanitize(c_tag)
	cam["deact"] = !can_use()
	cam["camera"] = handle_of(src)
	cam["omni"] = always_visible
	cam["x"] = x
	cam["y"] = y
	cam["z"] = z
	return cam

/obj/machinery/camera/proc/update_coverage(network_change = 0 as num) as null
	if(network_change)
		var/list/open_networks = difflist(network, GLOB.restricted_camera_networks)
		// Add or remove camera from the camera net as necessary
		if(on_open_network && !open_networks.len)
			GLOB.cameranet.removeCamera(src)
		else if(!on_open_network && open_networks.len)
			on_open_network = 1
			GLOB.cameranet.addCamera(src)
	else
		GLOB.cameranet.updateVisibility(src, 0)

// Resets the camera's wires to fully operational state. Used by one of Malfunction abilities.
/obj/machinery/camera/proc/reset_wires() as null
	if(!wiring_of(src))
		return
	atom_fix() // Fix the camera
	wires_repair(src)
	update_coverage()

// ---- the wires ----


/obj/machinery/camera/proc/wire_lights() as /list /*returns: list(text)*/
	return list(
		"The focus light is [(view_range == initial(view_range)) ? "on" : "off"].",
		"The power link light is [can_use() ? "on" : "off"].",
		"The camera light is [light_disabled ? "off" : "on"].",
		"The alarm light is [alarm_on ? "on" : "off"].")

/// The focus wire cut shortens the view; mended, it is back.
/obj/machinery/camera/proc/focus_wire_cut(datum/notice/wire_cut/A) as null
	var/datum/notice/wire_cut/N = A
	setViewRange(N.mended ? initial(view_range) : short_range)

/obj/machinery/camera/proc/focus_wire_pulsed(datum/act/A) as null
	setViewRange(view_range == initial(view_range) ? short_range : initial(view_range))

/// The power wire cut switches the camera off; mended, back on.
/obj/machinery/camera/proc/power_wire_cut(datum/notice/wire_cut/A) as null
	var/datum/notice/wire_cut/N = A
	if(status && !N.mended || !status && N.mended)
		deactivate(N.user, 1)

/obj/machinery/camera/proc/light_wire_cut(datum/notice/wire_cut/A) as null
	var/datum/notice/wire_cut/N = A
	light_disabled = !N.mended

/obj/machinery/camera/proc/light_wire_pulsed(datum/act/A) as null
	light_disabled = !light_disabled

/obj/machinery/camera/proc/alarm_wire_cut(datum/notice/wire_cut/A) as null
	var/datum/notice/wire_cut/N = A
	if(!N.mended)
		triggerCameraAlarm()
	else
		cancelCameraAlarm()

/obj/machinery/camera/proc/alarm_wire_pulsed(datum/act/A) as null
	visible_message("[icon2html(src, exterior_viewers(src))] *beep*", "[icon2html(src, exterior_viewers(src))] *beep*")

/obj/machinery/camera/proc/install_viewer_hud() as null
	rel_add(src, nameof(client_huds), GLOB.global_hud.whitense)
