/obj/machinery/vr_sleeper
	name = "virtual reality sleeper"
	desc = "A fancy bed with built-in sensory I/O ports and connectors to interface users' minds with their bodies in virtual reality."
	icon = 'icons/obj/Cryogenic2.dmi'
	icon_state = "body_scanner_0"
	flags = REMOTEVIEW_ON_ENTER

	var/base_state = "body_scanner_" as text

	density = TRUE
	anchored = TRUE
	// No view fields (relations step 3): `occupant` is still an ordinary
	// var every reader here uses, but this slot's own on_link()/on_unlink()
	// (below) are its only writer now.
	var/mob/living/carbon/human/avatar
	var/datum/effect/effect/system/smoke_spread/bad/smoke

	var/eject_dead = TRUE as num

	var/mirror_first_occupant = TRUE as num	// Do we force the newly produced body to look like the occupant?

	var/spawn_with_clothing = TRUE as num		// Do we spawn the avatar with clothing?

	/// If we have a perfect replica of the mob's species that is entering us!
	/// Because of our player population, I have defaulted this to TRUE.
	/// If you are a downstream and want to have people spawn as VR prometheans by default, change this to FALSE
	var/perfect_replica = TRUE as num

	use_power = USE_POWER_IDLE

CAPABILITIES(/obj/machinery/vr_sleeper)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/vr_sleeper), maintenance_flags = MACHINE_MAINT_STANDARD))
	configure(light_glow(color = "#FF0000"))
	configure(uses_power(idle = 15, active = 200))
	default_parts()
	started_work(step = PROC_REF(work_step), starts = TRUE, gate = PROC_REF(vr_occupied))
	owns_one(nameof(smoke), /datum/effect/effect/system/smoke_spread/bad, starts = /datum/effect/effect/system/smoke_spread/bad)
	extend(/datum/act/hit/emp, instead(then(PROC_REF(vr_sleeper_emp))))
	op("use_crowbar", tool(TOOL_CROWBAR), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(crowbar_used)))
	op("vr_sleeper_scan", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 2), label("Use"), then(PROC_REF(interaction_scan)))
	op("vr_sleeper_enter", item(/mob), gesture(GESTURE_DRAG), priority(OP_PRIORITY_DEFAULT - 1), label("Insert"), when(req(PROC_REF(drag_meant))), needs(req(PROC_REF(vr_entry_reason))), starts(PROC_REF(vr_entry_started)), wait(2 SECONDS, keeps = TARGET_PRESENT | STAY | ADJACENT), then(PROC_REF(interaction_enter)))
	op("vr_sleeper_eject", inputs(hand(), menu()), ungated(), answers(INTENT_EJECT), label("Eject VR Capsule"), needs(req_adjacent(), req_capable()), then(PROC_REF(interaction_eject)))
	op("vr_sleeper_climb_in", menu(inspect_only = TRUE), label("Enter VR Capsule"), needs(req_adjacent(), req_capable(), req(PROC_REF(vr_entry_reason))), starts(PROC_REF(vr_entry_started)), wait(2 SECONDS), then(PROC_REF(interaction_climb_in)))
	ref_one(nameof(avatar), /mob/living/carbon/human)

/obj/machinery/vr_sleeper/perfect
	perfect_replica = TRUE

/// Sealed occupant slot (C8, containment.md §10, relations step 3).
/datum/relation_definition/slot/occupant/vr_pod
	holder = /obj/machinery/vr_sleeper
	slot_id = OCCUPANT_SLOT_VR_POD
	name = "VR pod"

/// The pod holds someone (the occupant slot's link/unlink publishes the slot key on the pod).
/obj/machinery/vr_sleeper/proc/vr_occupied() as num
	return slot_item(OCCUPANT_SLOT_VR_POD) ? TRUE : FALSE

/// Watches its occupant (death, power loss) while it has one.
// its occupant exits VR (phase 2, while the slot still holds them; phase 3 spills them).
/obj/machinery/vr_sleeper/lifecycle_dematerialize()
	var/mob/living/carbon/human/occupant = slot_item(OCCUPANT_SLOT_VR_POD)
	if(occupant && occupant.vr_link())
		occupant.vr_link().exit_vr()
	..()

/// Watches its occupant (death, power loss) while it has one (the declaration above).
/obj/machinery/vr_sleeper/proc/work_step(datum/act/timer/A) as null
	var/mob/living/carbon/human/occupant = src?.slot_item(OCCUPANT_SLOT_VR_POD)
	if(!operable())
		if(occupant)
			occupant.exit_vr(FALSE)
			visible_message(span_infoplain(span_bold("\The [src]") + " emits a low droning sound, before the pod door clicks open."))
		return
	else if(eject_dead && occupant && occupant.stat == DEAD) // If someone dies somehow while inside, spit them out.
		visible_message(span_warning("\The [src] sounds an alarm, swinging its hatch open."))
		occupant.exit_vr(FALSE)

/// The look (the draw sweep: from its template).
/obj/machinery/vr_sleeper/draw(datum/look/look)
	..()
	look.state("[base_state][appearance_occupied()]")

/// 1 while the pod holds an occupant, else 0.
/obj/machinery/vr_sleeper/proc/appearance_occupied() as num
	return slot_item(OCCUPANT_SLOT_VR_POD) ? 1 : 0

/obj/machinery/vr_sleeper/examine(mob/user)
	var/mob/living/carbon/human/occupant = slot_item_real(OCCUPANT_SLOT_VR_POD)
	. = ..()
	if(occupant)
		. += span_notice("[occupant] is inside.")

/obj/machinery/vr_sleeper/proc/interaction_scan(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	var/mob/living/carbon/human/occupant = src?.slot_item(OCCUPANT_SLOT_VR_POD)
	add_fingerprint(user)

	if(occupant && (istype(I, /obj/item/healthanalyzer) || istype(I, /obj/item/robotanalyzer)))
		I.attack(occupant, user)
	return OP_OK

/obj/machinery/vr_sleeper/proc/crowbar_used(datum/act/op/A) as num
	var/mob/living/carbon/human/occupant = src?.slot_item(OCCUPANT_SLOT_VR_POD)
	if(!panel_open)
		return OP_OK
	if(occupant && avatar())
		avatar().exit_vr()
		rel_clear(src, nameof(avatar))
		perform_exit()
	return OP_DECLINE

/// The old MouseDrop_T guard for the dragged mob.
/obj/machinery/vr_sleeper/proc/drag_meant(datum/act/op/A) /*returns: path*/
	if(isliving(A.dragged))
		return null
	return /datum/msg/req_failed

/obj/machinery/vr_sleeper/proc/interaction_enter(datum/act/op/A) as num
	go_in_timed_done(A.dragged, A.actor)
	return OP_OK

/obj/machinery/vr_sleeper/proc/vr_entry_target(datum/act/op/A) as /atom/movable
	return A.key == "vr_sleeper_enter" ? A.dragged : A.actor

/obj/machinery/vr_sleeper/proc/vr_entry_reason(datum/act/op/A) as text
	var/mob/M = vr_entry_target(A)
	if(A.key == "vr_sleeper_enter" && !read_once(!A.actor.stat && !A.actor.lying && Adjacent(A.actor) && M.Adjacent(A.actor) && isliving(M)))
		return "You cannot put them into the capsule from here."
	if(!operable())
		return "The capsule is not operational."
	if(!ishuman(M))
		return "\The [src] rejects [M] with a sharp beep."
	if(slot_item(OCCUPANT_SLOT_VR_POD))
		return "\The [src] is already occupied."
	return null

/obj/machinery/vr_sleeper/proc/vr_entry_started(datum/act/op/A) as null
	var/mob/M = vr_entry_target(A)
	if(M == A.actor)
		act_message(A.actor, src, others = "%U% starts climbing into %T%.")
	else
		act_message(A.actor, M, others = "%U% starts putting %T% into \the [src].")

/// An EMP throws the occupant out of VR, maybe frying their brain on the way.
/obj/machinery/vr_sleeper/proc/vr_sleeper_emp(datum/act/hit/emp/A) as text
	var/datum/damage_packet/packet = A.packet
	var/mob/living/carbon/human/occupant = slot_item(OCCUPANT_SLOT_VR_POD)
	if(!operable())
		return HOOK_DECLINE
	var/severity = packet.severity

	if(occupant)
		// This will eject the user from VR
		// ### Fry the brain? Yes. Maybe.
		if(prob(15 / ( severity / 4 )) && occupant.species.has_organ[O_BRAIN] && occupant.organ_in(O_BRAIN))
			var/obj/item/organ/O = occupant.organ_in(O_BRAIN)
			occupant.injure(INJURY_NEURAL, severity * 2, O, src)
			visible_message(span_danger("\The [src]'s internal lighting flashes rapidly, before the hatch swings open with a cloud of smoke."), chat_type = MESSAGE_TYPE_WARNING)
			smoke.set_up(severity, 0, src)
			smoke.start("#202020")
		perform_exit()
	return HOOK_DECLINE

/obj/machinery/vr_sleeper/proc/interaction_eject(datum/act/op/A) as num
	var/mob/user = A.actor
	var/mob/living/carbon/human/occupant = src?.slot_item(OCCUPANT_SLOT_VR_POD)
	if(!operable() || occupant && occupant.stat == DEAD)
		perform_exit()
	else
		go_out()
	add_fingerprint(user)
	return TRUE

/obj/machinery/vr_sleeper/proc/interaction_climb_in(datum/act/op/A) as num
	var/mob/user = A.actor
	go_in_timed_done(user, user)
	add_fingerprint(user)
	return TRUE

/obj/machinery/vr_sleeper/relaymove(mob/user as mob)
	..()
	if(user.incapacitated())
		return 0 //maybe they should be able to get out with cuffs, but whatever
	perform_exit()

/obj/machinery/vr_sleeper/proc/go_in_timed_done(mob/M, mob/user) as null
	var/mob/living/carbon/human/occupant = src?.slot_item(OCCUPANT_SLOT_VR_POD)
	if(occupant)
		to_chat(user, span_warning("\The [src] is already occupied."))
		return
	M.stop_pulling()
	if(!move_into(src, OCCUPANT_SLOT_VR_POD, M))
		return

	if(M.has_brain_worms())
		to_chat(user, span_warning("\The [src] rejects [M] with a sharp beep."))
		return

	set_use_power(USE_POWER_ACTIVE)
	enter_vr()

/obj/machinery/vr_sleeper/proc/go_out() as null
	var/mob/living/carbon/human/occupant = src?.slot_item(OCCUPANT_SLOT_VR_POD)
	if(!occupant)
		return

	if(avatar())
		ask_leave_vr(PROC_REF(perform_exit_confirmed))
		return

	perform_exit()

/// The avatar is asked to leave; `handler` runs on a yes.
/obj/machinery/vr_sleeper/proc/ask_leave_vr(handler as text) as null
	open_request_valid(src, /datum/prompt/yes_no, handler, PROC_REF(asked_is_avatar), answerer = avatar(), title = "Leave VR?", question = "Someone wants to remove you from virtual reality. Do you want to leave?", timeout = 0)

/// Re-checked on the answer: they are still this pod's avatar.
/obj/machinery/vr_sleeper/proc/asked_is_avatar(datum/request/R) as num
	return avatar() == R.answerer

/obj/machinery/vr_sleeper/proc/perform_exit_confirmed(datum/act/request/A) as null
	if(!A.answer || !A.answer.value)
		return
	perform_exit()

//The actual bulk of the exit code.
/obj/machinery/vr_sleeper/proc/perform_exit() as null
	var/mob/living/carbon/human/occupant = src?.slot_item(OCCUPANT_SLOT_VR_POD)
	if(!occupant)
		return

	rel_clear(src, nameof(avatar))

	if(occupant.vr_link())
		occupant.vr_link().exit_vr(FALSE)

	occupant.reset_perspective() // Needed for returning from VR
	// The occupant slot is the only thing in this machine that should ever
	// leave here: everything else (circuit, parts) lives in its own default
	// slot (machine_internals) now, so the old "eject everything except a
	// hand-kept exclude list" loop is gone.
	slot_remove(occupant, get_turf(src))
	set_use_power(USE_POWER_IDLE)

/obj/machinery/vr_sleeper/proc/enter_vr() as null
	var/mob/living/carbon/human/occupant = src?.slot_item(OCCUPANT_SLOT_VR_POD)

	// No mob to transfer a mind from
	if(!occupant)
		return

	// No mind to transfer
	if(!occupant.mind)
		return

	// Mob doesn't have an active consciousness to send/receive from
	if(occupant.stat == DEAD)
		return

	rel_set(src, nameof(avatar), occupant.vr_link())
	// If they've already enterred VR, and are reconnecting, prompt if they want a new body
	if(avatar())
		open_request(src, /datum/prompt/yes_no, PROC_REF(vr_reuse_answered), answerer = occupant, title = "New avatar", question = "You already have a [avatar().stat == DEAD ? "" : "deceased "]Virtual Reality avatar. Would you like to use it?", ask_flags = ASK_INSIDE, timeout = 0)
		return
	vr_choose_avatar(occupant)

/obj/machinery/vr_sleeper/proc/vr_reuse_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/living/carbon/human/occupant = A.request.answerer
	if(A.answer.value && avatar())
		vr_reenter(occupant)
		return
	// Delink the mob
	link_break(occupant, LK_VR_LINK)
	rel_clear(src, nameof(avatar))
	vr_choose_avatar(occupant)

/// Asks where the new avatar spawns and whether it is a creature; vr_avatar_chosen() makes it.
/obj/machinery/vr_sleeper/proc/vr_choose_avatar(mob/living/carbon/human/occupant) as null
	var/list/vr_landmarks /*: list(text) */ = list()
	for(var/obj/effect/landmark/virtual_reality/sloc in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		vr_landmarks += sloc.name
	open_request_valid(src, /datum/prompt/choice, PROC_REF(location_chosen), PROC_REF(occupant_inside), answerer = occupant, title = "Spawn location", question = "Please select a location to spawn your avatar at:", choices = vr_landmarks, timeout = 0)

/// Re-checked on every answer of the avatar choice: the asked is still the one inside the pod.
/obj/machinery/vr_sleeper/proc/occupant_inside(datum/request/R) as num
	return slot_item(OCCUPANT_SLOT_VR_POD) == R.answerer

/// Which creature to be: the spawn location is kept on the question.
/datum/prompt/yes_no/vr_avatar_mob
	var/location //: num|text|null

/datum/prompt/choice/vr_avatar_creature
	var/location //: num|text|null

/// Spawn location, then "as a creature?", then which creature. The occupant stays in the pod throughout.
/obj/machinery/vr_sleeper/proc/location_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	open_request_valid(src, /datum/prompt/yes_no/vr_avatar_mob, PROC_REF(as_mob_answered), PROC_REF(occupant_inside), answerer = A.request.answerer, title = "Join as a mob?", question = "Would you like to play as a different creature?", location = A.answer.value, timeout = 0)

/obj/machinery/vr_sleeper/proc/as_mob_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/yes_no/vr_avatar_mob/R = A.request
	if(A.answer.value)
		open_request_valid(src, /datum/prompt/choice/vr_avatar_creature, PROC_REF(creature_chosen), PROC_REF(occupant_inside), answerer = R.answerer, title = "Mob list", question = "Please select a creature:", choices = GLOB.vr_mob_tf_options, location = R.location, timeout = 0)
		return
	vr_avatar_chosen(R.answerer, R.location, null)

/obj/machinery/vr_sleeper/proc/creature_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/vr_avatar_creature/R = A.request
	vr_avatar_chosen(R.answerer, R.location, GLOB.vr_mob_tf_options[A.answer.value])

/obj/machinery/vr_sleeper/proc/vr_avatar_chosen(mob/living/carbon/human/occupant, S as num|text, tf) as null
	if(avatar())
		return
	for(var/obj/effect/landmark/virtual_reality/i in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		if(i.name == S)
			S = i
			break

	if(!perfect_replica)
		rel_set(src, nameof(avatar), new /mob/living/carbon/human(S, "Virtual Reality Avatar"))
	else
		rel_set(src, nameof(avatar), new /mob/living/carbon/human(src, occupant.species.name))

	// If the user has a non-default (Human) bodyshape, make it match theirs.
	if(occupant.species.name != "Promethean" && occupant.species.name != "Human" && mirror_first_occupant)
		avatar().shapeshifter_change_shape(occupant.species.name)
	avatar().forceMove(get_turf(S))			// Put the mob on the landmark, instead of inside it

	occupant.enter_vr(avatar())
	if(spawn_with_clothing)
		SSjob.equip_rank(avatar(),"Visitor", 1, FALSE)
	grant(avatar(), granted_verb(/mob/living/carbon/human/proc/perform_exit_vr), avatar())
	grant(avatar(), granted_verb(/mob/living/carbon/human/proc/vr_transform_into_mob), avatar())
	grant(avatar(), granted_verb(/mob/living/proc/set_size), avatar())
	avatar().set_virtual_reality_mob(TRUE)

	//This handles all the 'We make it look like ourself' code.
	//We do this BEFORE any mob tf so prefs  carry over properly!
	if(perfect_replica)
		avatar().species.create_organs(avatar()) // Reset our organs/limbs.
		avatar().restore_all_organs()
		avatar().client.prefs.copy_to(avatar())
		avatar().dna.ResetUIFrom(avatar())
		avatar().sync_dna_traits(TRUE) // Traitgenes Sync traits to genetics if needed
		avatar().sync_organ_dna()
		avatar().initialize_vessel()

	PUBLISH(avatar(), human_dna_finalized)

	if(tf)
		var/mob/living/new_form = avatar().transform_into_mob(tf, TRUE) // No need to check prefs when the occupant already chose to transform.
		if(isliving(new_form)) // Make sure the mob spawned properly.
			grant(new_form, granted_verb(/mob/living/proc/vr_revert_mob_tf), new_form)
			new_form.set_virtual_reality_mob(TRUE)

	grant(avatar(), granted_verb(/mob/living/carbon/human/proc/perform_exit_vr), avatar()) //ahealing removes the prommie verbs and the VR verbs, giving it back
	avatar().status_at_least(STAT_SLEEPING, 1)

	// Prompt for username after they've enterred the body.
	open_request_valid(src, /datum/prompt/text, PROC_REF(vr_avatar_named), PROC_REF(asked_is_avatar), answerer = avatar(), title = "Name change", question = "You are entering virtual reality. Your username is currently [src.name]. Would you like to change it to something else?", max_len = MAX_NAME_LEN, timeout = 0)

/obj/machinery/vr_sleeper/proc/vr_avatar_named(datum/act/request/A) as null
	if(A.answer && A.answer.value)
		avatar().set_real_name(A.answer.value)
		avatar().name = A.answer.value

/obj/machinery/vr_sleeper/proc/vr_reenter(mob/living/carbon/human/occupant) as null
	// If TFed, revert TF. Easier than coding mind transfer stuff for edge cases.
	if(avatar().tfed_into_mob_check())
		var/mob/living/M = avatar()
		if(istype(M)) // Sanity check, though shouldn't be needed since this is already checked by the proc.
			M.revert_mob_tf()
	occupant.enter_vr(avatar())

/// avatar (a relation view: it reads null once the target is deleted).
/obj/machinery/vr_sleeper/proc/avatar() as /mob/living/carbon/human
	return avatar
