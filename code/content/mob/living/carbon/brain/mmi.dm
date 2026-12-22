/obj/item/mmi
	name = "man-machine interface"
	desc = "The Warrior's bland acronym, MMI, obscures the true horror of this monstrosity."
	icon = 'icons/obj/assemblies.dmi'
	icon_state = "mmi_empty"
	w_class = ITEMSIZE_NORMAL

	req_access = list(ACCESS_ROBOTICS)

	// The occupant (the mind's view mob) belongs to this MMI's mind host
	// component (code/modules/mob/mind_host.dm); its status is read from
	// `brainobj` when there is one.

	var/locked = 0 as num
	var/obj/item/organ/internal/brain/brainobj = null	//The current brain organ.
	var/obj/mecha = null//This does not appear to be used outside of reference in mecha.dm.
	var/obj/item/radio/headset/mmi_radio/radio = null//Let's give it a radio.
	var/mob/living/body_backup = null //add reforming

	///Var for attack_self chain
	var/special_handling = FALSE as num

CAPABILITIES(/obj/item/mmi)
	configure(obj_rules(can_speak = TRUE))
	configure(item_handling(cavity_implantable = FALSE))
	ref_one(nameof(mecha)) // the mech we are installed in
	owns_one(nameof(body_backup), /mob/living)
	owns_one(nameof(radio), starts = /obj/item/radio/headset/mmi_radio)
	owns_one(nameof(mind_host), /datum/mind_host, starts = when(not(nameof(hosts_no_mind)), /datum/mind_host)) // it holds a mind
	on_notice(/datum/notice/hit/emp, then(PROC_REF(emp_interference)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	op("mmi_self", in_hand(), label("Upend"), then(PROC_REF(mmi_self)))
	op("mmi_verb_toggle_radio", inputs(hand(), menu(button = "Toggle Brain Radio")), answers(INTENT_TOGGLE), label("Toggle Brain Radio"), when(carried()), then(PROC_REF(mmi_verb_toggle_radio)))
	owns_one(nameof(brainobj), on_destroy = ON_DESTROY_CONTAINED)

/// An inert MMI hosts no mind (no mind host is made for it).
/obj/item/mmi/var/hosts_no_mind = FALSE as num

/// The occupant view mob (the hosted mind lives there), if any.
/obj/item/mmi/proc/get_occupant() as /mob/living/carbon/brain
	return hosted_view()

/// Seat `B` as this MMI's brain tissue: the occupant's status reads it.
/obj/item/mmi/proc/set_brain(obj/item/organ/internal/brain/B) as null
	if(B)
		B.preserved = TRUE
	move_into(src, nameof(src.brainobj), B)
	var/datum/mind_host/host = get_mind_host(src)
	host?.set_tissue(B)

/// Make this MMI hold `L`'s character (by reference). With `move_mind`, `L`'s
/// mind comes along too; otherwise the mind is expected elsewhere (a borg).
/obj/item/mmi/proc/take_identity(mob/living/L, move_mind = FALSE as num) as /mob/living/carbon/brain
	var/datum/mind_host/host = get_mind_host(src)
	var/mob/living/carbon/brain/view = host.receive_mind(move_mind ? L.mind : null, "[L] placed into [src]")
	view.bind_identity(L.mind ? L.mind.get_identity() : L.identity())
	update_occupied_state()
	return view

/// Name and icon for the MMI's current occupancy.
/obj/item/mmi/proc/update_occupied_state() as null
	var/mob/living/carbon/brain/view = get_occupant()
	if(!view)
		name = initial(name)
		set_icon_state("mmi_empty")
		return
	name = "[initial(name)] ([view.real_name])"
	set_icon_state("mmi_full")
	locked = 1

/// Old Toggle Brain Radio verb: Enables or disables the integrated brain radio, which is only usable outside of a body.
/obj/item/mmi/proc/mmi_verb_toggle_radio(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user.canmove || user.stat || user.restrained())
		return 0

	if (radio.radio_enabled == 1)
		radio.radio_enabled = 0
		to_chat (user, "You have disabled the [src]'s radio.")
		to_chat (get_occupant(), "Your radio has been disabled.")
	else if (radio.radio_enabled == 0)
		radio.radio_enabled = 1
		to_chat (user, "You have enabled the [src]'s radio.")
		to_chat (get_occupant(), "Your radio has been enabled.")
	else
		to_chat (user, "You were unable to toggle the [src]'s radio.")

/// Old attackby.
/obj/item/mmi/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	var/mob/living/carbon/brain/occupant = get_occupant()
	// An empty view with no brain behind it (left after its mind was released) doesn't block a new brain.
	if(istype(O,/obj/item/organ/internal/brain) && (!occupant || (!occupant.mind && !brainobj))) //Time to stick a brain in it --NEO
		var/obj/item/organ/internal/brain/B = O
		if(B.is_brain_dead())
			to_chat(user, span_warning("That brain is well and truly dead."))
			return OP_PASS
		var/mob/living/carbon/brain/view = B.hosted_view()
		if(!view)
			to_chat(user, span_warning("You aren't sure where this brain came from, but you're pretty sure it's useless."))
			return OP_PASS
		if(view.identity().has_genetic_effect(/datum/body_effect/no_borg))	//Can't be shoved in an MMI.
			to_chat(user, span_warning("\The [src] appears to reject this brain.  It is incompatible."))
			return OP_PASS

		act_message(user, src, others = span_infoplain(span_bold("%U%") + " sticks \a [O] into %T%."))
		user.drop_item()
		insert_brain(B, "brain placed in [src] by [key_name(user)]")

		feedback_inc("cyborg_mmis_filled",1)

		return OP_PASS

	if((istype(O,/obj/item/card/id)||istype(O,/obj/item/pda)) && occupant)
		if(allowed(user))
			locked = !locked
			to_chat(user, span_notice("You [locked ? "lock" : "unlock"] the brain holder."))
		else
			to_chat(user, span_warning("Access denied."))
		return OP_PASS
	if(occupant)
		O.attack(occupant, user)//Oh noooeeeee
		return OP_PASS
	return OP_DECLINE

/// Seat a removed brain: the organ becomes the tissue and its view (with the
/// mind) moves into this MMI. Nothing is copied.
/obj/item/mmi/proc/insert_brain(obj/item/organ/internal/brain/B, reason = "brain inserted" as text) as null
	var/datum/mind_host/host = get_mind_host(src)
	if(host.view && !host.view.mind && !brainobj)
		log_game("MIND: [src] discarded its empty view to seat [B]: [reason]")
		host.discard_view()
	set_brain(B)
	host.adopt_view(get_mind_host(B), reason)
	update_occupied_state()

/// Old attack_self: upend the MMI. Subtypes with special_handling fall through.
/obj/item/mmi/proc/mmi_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(special_handling)
		return OP_DECLINE
	if(!get_occupant())
		to_chat(user, span_warning("You upend the MMI, but there's nothing in it."))
	else if(locked)
		to_chat(user, span_warning("You upend the MMI, but the brain is clamped into place."))
	else
		to_chat(user, span_notice("You upend the MMI, spilling the brain onto the floor."))
		eject_brain(get_turf(user), "spilled from [src] by [key_name(user)]")
	return TRUE

/// Take the brain organ out; the occupant (and its mind) goes with it. The
/// organ keeps its lesions, so damage and treatment carry on.
/obj/item/mmi/proc/eject_brain(atom/destination, reason = "ejected" as text) as /obj/item/organ/internal/brain
	// Detached before it leaves our contents; set_brain(null) below then only drops the tissue.
	var/obj/item/organ/internal/brain/brain = brainobj ? rel_take(src, nameof(brainobj)) : null
	if(!brain)	// An MMI filled without an organ (borging) grows one to carry the mind.
		brain = new(destination)
	brain.preserved = FALSE
	if(!destination)
		destination = drop_location()
	if(destination)
		brain.forceMove(destination)
	else
		brain.moveToNullspace()
	// The view moves to the organ before the MMI lets go of its tissue, so it is never tissue-less.
	var/datum/mind_host/brain_host = get_mind_host(brain)
	brain_host.adopt_view(get_mind_host(src), reason)
	set_brain(null)
	update_occupied_state()
	return brain

/obj/item/mmi/relaymove(mob/user, direction as num)
	if(user.stat || user.has_status(STAT_STUNNED))
		return
	var/obj/item/rig/rig = src.get_rig()
	if(rig)
		if(istype(rig,/obj/item/rig))
			rig.forced_move(direction, user)

// the occupant view is discarded before the tissue (the borg's mmi var empties on its own).
/obj/item/mmi/on_destroy(force as num)
	// The occupant goes first: deleting the tissue under a live view would kill it for nothing.
	var/datum/mind_host/host = get_mind_host(src)
	host?.discard_view()
	..()

/obj/item/mmi/radio_enabled
	name = "radio-enabled man-machine interface"
	desc = "The Warrior's bland acronym, MMI, obscures the true horror of this monstrosity. This one comes with a built-in radio. Wait, don't they all?"

/obj/item/mmi/proc/emp_interference(datum/notice/hit/emp/A) as null
	var/datum/notice/hit/emp/N = A
	var/mob/living/carbon/brain/occupant = get_occupant()
	if(!occupant)
		return
	switch(N.packet.severity)
		if(EMP_HEAVY)
			occupant.emp_damage += rand(20,30)
		if(EMP_MEDIUM)
			occupant.emp_damage += rand(10,20)
		if(EMP_LIGHT)
			occupant.emp_damage += rand(5,10)
		if(EMP_HARMLESS)
			occupant.emp_damage += rand(0,5)
	PUBLISH_CHANGE(occupant, MOB_KEY_HEALTH)

/obj/item/mmi/digital
	var/searching = 0 as num
	req_access = list(ACCESS_ROBOTICS)
	locked = 0
	mecha = null//This does not appear to be used outside of reference in mecha.dm.
	var/ghost_query_type = null //: path|null
	var/datum/ghost_query/Q //This is used so we can unregister ourself.
	special_handling = TRUE
	///Var for attack_self chain
	var/is_digital_robot = FALSE as num

CAPABILITIES(/obj/item/mmi/digital)
	setup(PROC_REF(boot_synthetic_view))
	owns_one(nameof(Q), /datum/ghost_query)
	op("pass", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Interaction pass"), passes())
	op("digital_mmi_self", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Boot"), then(PROC_REF(digital_mmi_self)))

/// Declared setup: boot synthetic view, after the complete parent chain.
/obj/item/mmi/digital/proc/boot_synthetic_view() as null
	// A synthetic mind host: an empty view waits for a mind, with no tissue.
	var/datum/mind_host/host = get_mind_host(src)
	var/mob/living/carbon/brain/view = host.receive_mind(null, "[src] booted")
//	view.add_language(LANGUAGE_ROBOT_TALK)//No binary without a binary communication device
	view.add_language(LANGUAGE_GALCOM)
	view.add_language(LANGUAGE_EAL)
	view.status_set(STAT_MUTED, 0)

/obj/item/mmi/digital/update_occupied_state()
	return

/obj/item/mmi/digital/examine(mob/user)
	. = ..()

	var/mob/living/carbon/brain/occupant = get_occupant()
	if(occupant?.key)
		switch(occupant.stat)
			if(CONSCIOUS)
				if(!occupant.client)
					. += span_warning("It appears to be in stand-by mode.") //afk
			if(UNCONSCIOUS)
				. += span_warning("It doesn't seem to be responsive.")
			if(DEAD)
				. += span_deadsay("It appears to be completely inactive.")
	else
		. += span_deadsay("It appears to be completely inactive.")

/obj/item/mmi/digital/take_identity(mob/living/L, move_mind = TRUE as num)
	. = ..()
	var/mob/living/carbon/brain/view = .
	if(view.stat == DEAD) // A synthetic host has no tissue to decay: the view boots alive.
		view.return_from_death("booted in [src]", src, REVIVE_IGNORE_WINDOW)
	else
		view.set_stat(CONSCIOUS)

/// Old attack_self: boot the device. Subtypes with is_digital_robot fall through.
/obj/item/mmi/digital/proc/digital_mmi_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(is_digital_robot)
		return OP_DECLINE
	var/mob/living/carbon/brain/occupant = get_occupant()
	if(occupant && !occupant.key && searching == 0)
		//Start the process of searching for a new user.
		to_chat(user, span_blue("You carefully locate the manual activation switch and start the [src]'s boot process."))
		request_player()
	return OP_OK

/obj/item/mmi/digital/proc/request_player() as null
	if(!ghost_query_type)
		return
	searching = 1

	rel_set(src, nameof(Q), new ghost_query_type())
	observe(Q, /datum/notice/ghost_query_complete, src, then(PROC_REF(get_winner)))
	Q.query()

/obj/item/mmi/digital/proc/get_winner(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	if(Q && Q.candidates.len) //Q should NEVER get deleted but...whatever, sanity.
		var/mob/observer/dead/D = Q.candidates[1]
		transfer_personality(D)
	else
		reset_search()
	unobserve(Q, /datum/notice/ghost_query_complete, src)
	rel_clear(src, nameof(Q)) //get rid of the query

/obj/item/mmi/digital/proc/reset_search() as null //We give the players sixty seconds to decide, then reset the timer.
	if(get_occupant()?.key)
		return

	src.searching = 0

	var/turf/T = get_turf_or_move(src.loc)
	for (var/mob/M in exterior_viewers(T))
		M.show_message(span_blue("\The [src] buzzes quietly, and the golden lights fade away. Perhaps you could try again?"))

/// A ghost becomes this synthetic brain: a new IC character, so the player
/// joins the waiting view and gets a fresh mind (see the mind.dm guidelines).
/obj/item/mmi/digital/proc/transfer_personality(mob/candidate) as null
	announce_ghost_joinleave(candidate, 0, "They are occupying a synthetic brain now.")
	src.searching = 0
	var/mob/living/carbon/brain/view = get_occupant()
	log_game("MIND: [key_name(candidate)] joined [src] as a new synthetic intelligence")
	bind_player(view, candidate.ckey, as_ckey = TRUE)
	src.name = "[name] ([view.name])"
	to_chat(view, span_infoplain(span_bold("You are [src.name], brought into existence on [station_name()].")))
	to_chat(view, span_infoplain(span_bold("As a synthetic intelligence, you are designed with organic values in mind.")))
	to_chat(view, span_infoplain(span_bold("However, unless placed in a lawed chassis, you are not obligated to obey any individual crew member."))) //it's not like they can hurt anyone
	if(view.mind)
		view.mind.set_assigned_role(JOB_SYNTHETIC_BRAIN)

	var/turf/T = get_turf_or_move(src.loc)
	for (var/mob/M in exterior_viewers(T))
		M.show_message(span_blue("\The [src] chimes quietly."))

/obj/item/mmi/digital/robot
	name = "robotic intelligence circuit"
	desc = "The pinnacle of artifical intelligence which can be achieved using classical computer science."
	icon = 'icons/obj/module.dmi'
	icon_state = "mainboard"
	w_class = ITEMSIZE_NORMAL
	ghost_query_type = /datum/ghost_query/drone_brain
	is_digital_robot = TRUE

/// Declared setup: name robot view, after the complete parent chain.
/obj/item/mmi/digital/robot/proc/name_robot_view() as null
	var/mob/living/carbon/brain/view = get_occupant()
	view.set_real_name("[pick(list("ADA","DOS","GNU","MAC","WIN","NJS","SKS","DRD","IOS","CRM","IBM","TEX","LVM","BSD",))]-[rand(1000, 9999)]")
	view.name = view.real_name
	view.identity().real_name = view.real_name
	name = "[initial(name)] ([view.name])"

/obj/item/mmi/digital/robot/take_identity(mob/living/L, move_mind = TRUE as num)
	. = ..()
	var/mob/living/carbon/brain/view = .
	if(view.mind)
		view.mind.set_assigned_role(JOB_ROBOTIC_INTELLIGENCE)
	to_chat(view, span_notify("You feel slightly disoriented. That's normal when you're little more than a complex circuit."))

/obj/item/mmi/digital/posibrain
	name = "positronic brain"
	desc = "A cube of shining metal, four inches to a side and covered in shallow grooves."
	icon = 'icons/obj/assemblies.dmi'
	icon_state = "posibrain"
	w_class = ITEMSIZE_NORMAL
	ghost_query_type = /datum/ghost_query/posi_brain

/obj/item/mmi/digital/posibrain/request_player()
	set_icon_state("posibrain-searching")
	..()

/obj/item/mmi/digital/posibrain/take_identity(mob/living/L, move_mind = TRUE as num)
	. = ..()
	var/mob/living/carbon/brain/view = .
	if(view.mind)
		view.mind.set_assigned_role(JOB_POSITRONIC_BRAIN)
	to_chat(view, span_notify("You feel slightly disoriented. That's normal when you're just a metal cube."))
	set_icon_state("posibrain-occupied")

/obj/item/mmi/digital/posibrain/transfer_personality(mob/candidate)
	..()
	set_icon_state("posibrain-occupied")

/obj/item/mmi/digital/posibrain/reset_search() //We give the players sixty seconds to decide, then reset the timer.
	..()
	set_icon_state("posibrain")

/// Declared setup: name posibrain view, after the complete parent chain.
/obj/item/mmi/digital/posibrain/proc/name_posibrain_view() as null
	var/mob/living/carbon/brain/view = get_occupant()
	view.set_real_name("[pick(list("PBU","HIU","SINA","ARMA","OSI"))]-[rand(100, 999)]")
	view.name = view.real_name
	view.identity().real_name = view.real_name

// This type hosts no mind.
/obj/item/mmi/inert

/obj/item/mmi/inert
	hosts_no_mind = TRUE

// This is a 'fake' MMI that is used to let AIs control borg shells directly.
// This doesn't inherit from /digital because all that does is add ghost pulling capabilities, which this thing won't need.
/obj/item/mmi/inert/ai_remote
	name = "\improper AI remote interface"
	desc = "A sophisticated board which allows for an artificial intelligence to remotely control a synthetic chassis."
	icon = 'icons/obj/module.dmi'
	icon_state = "mainboard"
	w_class = ITEMSIZE_NORMAL

// The brain stays until Destroy(): the occupant's view is discarded before its tissue goes.
CAPABILITIES(/obj/item/mmi/digital/robot)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/drone/drones)))
	setup(PROC_REF(name_robot_view))

CAPABILITIES(/obj/item/mmi/digital/posibrain)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/positronics)))
	setup(PROC_REF(name_posibrain_view))
