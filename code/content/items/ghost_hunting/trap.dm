/obj/item/ghost_trap
	name = "spectral trap"
	desc = "A mechanically activated 'ghost trap'."
	gender = PLURAL
	icon = 'icons/obj/ghost_trap.dmi'
	icon_state = "item"
	w_class = ITEMSIZE_NORMAL
	var/deployed = FALSE as num
	var/obj/item/radio/intercom/science/ghost_reporter


CAPABILITIES(/obj/item/ghost_trap)
	configure(atom_rules(description_fluff = "A 'ghost trap' created by Krow Enterprise's Spectral Division. Used by self proclaimed ghost-hunters and \
	paranormal investigators to supposedly capture spirits and specters."))
	configure(movable_motion(throw_range = 7, throw_speed = 5))
	configure(item_handling(randpixel = 0, center_x = 0, center_y = 0))
	setup(PROC_REF(prepare_capture_experiment))
	configure(item_thrown(force = 0))
	// The captured entity working its way out (container_resist() starts it): two minutes.
	op("break_out", ai(), wait(2 MINUTES), then(PROC_REF(container_resist_timed_done)))
	ref_one(nameof(captured_entity))
	// Watches its catch every 2 s while it holds one; empty, it sleeps.
	every(2 SECONDS, then(PROC_REF(ghost_trap_step)), when = nameof(captured_entity))
	owns_one(nameof(ghost_reporter), /obj/item/radio/intercom/science, starts = /obj/item/radio/intercom/science, starts_args = NO_LOC) // made in nullspace
	op("free_occupant", hand(), priority(OP_PRIORITY_PART + 1), label("Free the occupant"), when(req(PROC_REF(can_free_occupant))), begins(MSG(ghost_trap/freeing)), wait(6 SECONDS), then(PROC_REF(occupant_freed)))
	op("deactivate", hand(), priority(OP_PRIORITY_PART), label("Deactivate"), when(req(PROC_REF(can_deactivate))), begins(MSG(ghost_trap/deactivating)), plays(SFX_MACHINES_CLICK, at_start = TRUE), wait(6 SECONDS), then(PROC_REF(trap_deactivated)))
	op("deploy", in_hand(), priority(OP_PRIORITY_PART), label("Deploy"), when(req(PROC_REF(can_deploy))), begins(MSG(ghost_trap/deploying)), wait(6 SECONDS), then(PROC_REF(trap_deployed)))
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("release_occupant_effect", inputs(hand(), menu(button = "Release Entity")), answers(INTENT_EJECT), label("Release Entity"), needs(req_adjacent(), req_capable()), then(PROC_REF(release_occupant_effect)))
	op("ghost_trap_hidden_vore_effect", menu(button = "Eat Entity"), label("Eat Entity"), needs(req_adjacent(), req_capable()), then(PROC_REF(ghost_trap_hidden_vore_effect)))

///The entity we currently have captured (a relation view).
/obj/item/ghost_trap/var/mob/captured_entity

/// Declared setup: prepare capture experiment, after its parents initialize.
/obj/item/ghost_trap/proc/prepare_capture_experiment() as null

	var/static/list/ghost_events /*: list(path = /datum/entry|null) */ = list(
		/datum/notice/world_ghost_captured = then(TYPE_PROC_REF(/datum/experiment_handler, try_run_spectral_experiment)),
		/datum/notice/world_wight_captured = then(TYPE_PROC_REF(/datum/experiment_handler, try_run_spectral_experiment)),
	)

	new /datum/experiment_handler(src, \
		allowed_experiments = list(/datum/experiment/ghost_capture), \
		config_mode = EXPERIMENT_CONFIG_UI, \
		config_flags = EXPERIMENT_CONFIG_ALWAYS_ACTIVE, \
		experiment_events = ghost_events)


// a captured entity is released onto the turf.
/obj/item/ghost_trap/on_destroy(force as num)
	var/mob/our_entity = captured_entity
	if(our_entity)
		remove_trait(our_entity, TRAIT_NO_TRANSFORM, src)
		our_entity.forceMove(get_turf(src))
	..()

/obj/item/ghost_trap/proc/release_occupant_effect(datum/act/op/A) as null
	var/mob/user = A.actor
	release_entity(user)

/obj/item/ghost_trap/proc/release_entity(mob/living/user) as null
	if(!isliving(user)) //no ghosts
		return

	if((user.loc == src))
		to_chat(user, span_warning("You need to be outside \the [src] to do this."))
		return

	if(captured_entity)
		var/mob/our_entity = captured_entity
		if(our_entity && (our_entity.loc == src))
			remove_trait(our_entity, TRAIT_NO_TRANSFORM, src)
			rel_clear(src, nameof(captured_entity))
			our_entity.forceMove(get_turf(src))
			return

	to_chat(user, span_info("There appears to be nothing in the trap!"))
	return

/obj/item/ghost_trap/draw(datum/look/look)
	..()

	if(deployed)
		look.state("on")
		return

	if(captured_entity)
		var/mob/our_entity = captured_entity
		if(our_entity)
			look.state("item_captured")
			return

		look.state(initial(icon_state))
		return
	look.state(initial(icon_state))

/// Watches its catch every 2 s while it holds one (declared above); empty, it sleeps.
/obj/item/ghost_trap/proc/ghost_trap_step(datum/act/timer/A) as null
	if(captured_entity)
		var/mob/our_entity = captured_entity
		if(our_entity && our_entity.loc != src)
			remove_trait(our_entity, TRAIT_NO_TRANSFORM, src)
			rel_clear(src, nameof(captured_entity))
			announce_escape(our_entity)

/obj/item/ghost_trap/proc/announce_escape(mob/our_entity) as null
	var/area/our_area = get_area(src)
	log_and_message_admins("[our_entity] escaped \the [name] at \the [our_area]", our_entity)
	ghost_reporter.autosay("Attention: Spectral event detected. Captured entity at [our_area] has breached containment.", "Spectral Trap", "Science", using_map.get_map_levels(z))

/obj/item/ghost_trap/proc/can_use(mob/user) as num
	return (user.IsAdvancedToolUser() && !isAI(user) && !user.stat && !user.restrained())

MSG_DEF(ghost_trap/deploying, span_danger("You begin deploying %T%!"), span_danger("%U% starts to deploy %T%."))
/datum/msg/ghost_trap/deploying
	chat_type = MESSAGE_TYPE_WARNING
MSG_DEF(ghost_trap/deployed, span_danger("You have deployed %T%!"), span_danger("%U% has deployed %T%."))
/datum/msg/ghost_trap/deployed
	chat_type = MESSAGE_TYPE_WARNING
MSG_DEF(ghost_trap/freeing, span_notice("You carefully begin to free something from %T%."), span_notice("%U% begins freeing something from %T%."))
MSG_DEF(ghost_trap/deactivating, span_notice("You begin deactivate %T%!"), span_danger("%U% starts to deactivate %T%."))
/datum/msg/ghost_trap/deactivating
	chat_type = MESSAGE_TYPE_WARNING
MSG_DEF(ghost_trap/deactivated, span_notice("You have deactivated %T%!"), span_danger("%U% has deactivated %T%."))
/datum/msg/ghost_trap/deactivated
	chat_type = MESSAGE_TYPE_WARNING

/// Old attack_self: a trap with something inside will not be used (a moment to deploy it is the "deploy" op).
/obj/item/ghost_trap/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor

	if(captured_entity)
		var/mob/our_entity = captured_entity
		if(our_entity)
			to_chat(user, "You are unable to use \the [src]! It beeps that it an entity contained inside!")
			return TRUE
	return TRUE

/// The trap is empty, not set up and the actor can work it.
/obj/item/ghost_trap/proc/can_deploy(datum/act/op/A) /*returns: path*/
	return (!captured_entity && !deployed && read_once(can_use(A.actor))) ? null : /datum/msg/req_failed

/obj/item/ghost_trap/proc/trap_deployed(datum/act/op/A) as null
	var/mob/user = A.actor
	act_message_t(user, src, /datum/msg/ghost_trap/deployed)
	play_sfx(src, SFX_MACHINES_CLICK, 1.4)

	set_deployed(TRUE)
	user.drop_from_inventory(src)
	set_anchored(TRUE)
	log_and_message_admins("has set up a [name] at \the [get_area(loc)]", user)

/obj/item/ghost_trap/container_resist(mob/living/escapee)
	if(!ismob(escapee))
		return
	visible_message(span_danger("Lights flicker and buzzers beep from \the [src], alerting that a containment breach is imminent!"), chat_type = MESSAGE_TYPE_WARNING)
	perform_op(escapee, src, "break_out", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)

/obj/item/ghost_trap/proc/container_resist_timed_done(datum/act/op/A) as num
	var/mob/living/escapee = A.actor
	remove_trait(escapee, TRAIT_NO_TRANSFORM, src)
	rel_clear(src, nameof(captured_entity))
	escapee.forceMove(get_turf(src))
	announce_escape(escapee)
	visible_message(span_danger("A loud buzzer rings out as \the [src] suddenly opens, alerting that a containment breach has ocurred!"), chat_type = MESSAGE_TYPE_WARNING)
	return OP_OK

/// Something is buckled to the trap and the actor can work it.
/obj/item/ghost_trap/proc/can_free_occupant(datum/act/op/A) /*returns: path*/
	return read_once(has_buckled_mobs() && can_use(A.actor)) ? null : /datum/msg/req_failed

/// The trap is set up, holds nobody and the actor can work it.
/obj/item/ghost_trap/proc/can_deactivate(datum/act/op/A) /*returns: path*/
	return (deployed && read_once(can_use(A.actor))) ? null : /datum/msg/req_failed

/obj/item/ghost_trap/proc/occupant_freed(datum/act/op/A) as null
	act_message(A.actor, src, others = span_notice("Something has been freed from %T% by %U%."))
	for(var/mob/buckled in src?.buckled_mob_list())
		unbuckle_mob(buckled)
	set_anchored(FALSE)
	set_deployed(FALSE)

/obj/item/ghost_trap/proc/trap_deactivated(datum/act/op/A) as null
	act_message_t(A.actor, src, /datum/msg/ghost_trap/deactivated)
	set_deployed(FALSE)
	set_anchored(FALSE)

/// Called when a ghost or phaser is captured by a ghosttrap: (mob/passing_entity)
ACTION(world_ghost_captured, atom/movable/passing_entity, FIXED, notice = /datum/notice/world_ghost_captured)

/obj/item/ghost_trap/proc/catch_ghost(mob/passing_entity) as null
	if(!ismob(passing_entity)) //wtf did you do
		return
	rel_set(src, nameof(captured_entity), passing_entity)

	if(isliving(passing_entity))
		var/mob/living/living_entity = passing_entity
		var/datum/shadekin/SK = living_entity.get_shadekin_state()
		living_entity.phase_in(get_turf(src), SK)

	passing_entity.forceMove(src)
	var/area/our_area = get_area(src)
	ghost_reporter.autosay("Attention: Spectral event detected. Trap activated at [our_area.name]", "Spectral Trap", "Science", using_map.get_map_levels(z))
	add_trait(passing_entity, TRAIT_NO_TRANSFORM, src)

	to_chat(passing_entity, span_danger("You feel a sudden sensation pulling you into \the [src]!"), type = MESSAGE_TYPE_WARNING)
	if(isobserver(passing_entity))
		to_chat(passing_entity, span_info("((You are incapable of moving or 'jumping' to turf by clicking, but can still escape via teleport or orbit!))"))

	PUBLISH(src, world_ghost_captured, passing_entity = passing_entity)

/// Called when a shadow wright passes by a ghosttrap: (obj/effect/shadow_wight)
ACTION(world_wight_captured, atom/movable/shadow_wight, FIXED, notice = /datum/notice/world_wight_captured)

/obj/item/ghost_trap/Crossed(atom/movable/AM)

	if(istype(AM, /obj/effect/shadow_wight))
		PUBLISH(src, world_wight_captured, shadow_wight = AM)
		visible_message(span_danger("A flurry of beams shoot into the air from \the [src] and into [AM], capturing and disintegrating it!"), chat_type = MESSAGE_TYPE_WARNING)
		return

	if(!ismob(AM)) //Only affects mobs!
		return

	//Ghost catching.
	var/mob/passing_entity = AM
	if(isobserver(passing_entity))
		var/mob/observer/dead/ghost = AM
		if(ghost.admin_ghosted || !ghost.interact_with_world)
			return

	//Catching phasers.
	if(!passing_entity.is_incorporeal())
		return

	if(deployed)
		visible_message(span_danger("A flurry of beams shoot into the air from \the [src]!"), chat_type = MESSAGE_TYPE_WARNING)
		SSmotiontracker.ping(src,100) // Clunk!
		catch_ghost(passing_entity)
		set_deployed(FALSE)
		set_anchored(FALSE)
		log_and_message_admins("has been captured at \the [get_area(loc)] by the [name], last touched by [forensic_data?.get_lastprint()]", passing_entity)

/obj/item/ghost_trap/proc/ghost_trap_hidden_vore_effect(datum/act/op/A) as null
	var/mob/user = A.actor
	eat_entity(user)

/obj/item/ghost_trap/proc/eat_entity(mob/living/user) as null
	if(!isliving(user)) //no ghosts
		return

	if((user in contents))
		to_chat(user, span_warning("You need to be inside \the [src] to do this."))
		return

	if(captured_entity)
		var/mob/our_entity = captured_entity
		if(our_entity && (our_entity.loc == src) && pref_allowed(our_entity, user, PREF_DEVOUR, PREF_ROLE_PREY))
			remove_trait(our_entity, TRAIT_NO_TRANSFORM, src)
			rel_clear(src, nameof(captured_entity))
			user.begin_instant_nom(user, our_entity, user, vore_selected_of(user))
			return

	to_chat(user, span_info("There appears to be nothing in the trap to eat!"))
	return

/// Old object verbs.
