///////////////////////////
// Dost thou even hoist? //
///////////////////////////

#define NORMAL_LAYER 3

/obj/item/hoist_kit
	name = "hoist kit"
	desc = "A setup kit for a hoist that can be used to lift things. The hoist will deploy in the direction you're facing."
	icon = 'icons/obj/hoists.dmi'
	icon_state = "hoist_case"

CAPABILITIES(/obj/item/hoist_kit)
	op("self", in_hand(), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/hoist_kit/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	new /obj/structure/hoist (get_turf(user), user.dir)
	act_message(user, null, MSG_SELF(span_notice("You deploy the hoist kit!")), \
		MSG_OTHERS(span_warning("%U% deploys the hoist kit!")), \
		MSG_BLIND(span_notice("You hear the sound of parts snapping into place.")))
	consume(src, user)
	return TRUE

/obj/effect/hoist_hook
	name = "hoist clamp"
	desc = "A clamp used to lift people or things."
	icon = 'icons/obj/hoists.dmi'
	icon_state = "hoist_hook"
	var/tmp/obj/structure/hoist/source_hoist
	can_buckle = TRUE
	anchored = TRUE
	plane = ABOVE_MOB_PLANE

/// Why the dragged thing can't be clamped on, or null (admission.md D6: a pure reason).
/obj/effect/hoist_hook/proc/attach_refusal(datum/act/op/A) as /datum/msg/instance
	var/atom/movable/held = A.dragged
	if(!istype(held) || !atom_rules_of(held).simulated || held.anchored)
		return msg_reason("you can't do that")
	if(source_hoist().hoistee())
		return msg_reason("[source_hoist().hoistee()] is already attached")
	if(use_check_failure(A.actor, 0))
		return msg_reason("you can't reach the clamp right now")
	return null

/// Old MouseDrop_T: clamp the dragged thing onto the hook. Replaces the buckle drag.
/obj/effect/hoist_hook/proc/interaction_hoist_hook_attach(datum/act/op/A) as num
	var/mob/user = A.actor
	var/atom/movable/AM = A.dragged
	source_hoist().attach_hoistee(AM)
	act_message(user, AM, MSG_SELF(span_danger("You attach %T% to \the [src].")), \
		MSG_OTHERS(span_danger("%U% attaches %T% to \the [src].")), \
		MSG_BLIND(span_danger("You hear something clamp into place.")), chat_type = MESSAGE_TYPE_INFO)
	return OP_OK

/obj/structure/hoist/proc/attach_hoistee(atom/movable/AM) as null
	if (get_turf(AM) != get_turf(source_hook))
		AM.forceMove(get_turf(source_hook))
	rel_set(src, nameof(hoistee), AM)
	if(ismob(AM))
		source_hook.buckle_mob(AM)
	AM.set_anchored(TRUE) // why isn't this being set by buckle_mob for silicons?
	source_hook.layer = AM.layer + 0.1

CAPABILITIES(/obj/effect/hoist_hook)
	drag_onto(PROC_REF(drop_input))
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(hook_blast_break))))
	op("swallow", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Swallow"), then(TYPE_PROC_REF(/atom, op_swallow)))
	op("hoist_hook_attach", item(/atom/movable), gesture(GESTURE_DRAG), priority(OP_PRIORITY_DEFAULT - 1), label("Attach"), needs(req(PROC_REF(attach_refusal))), then(PROC_REF(interaction_hoist_hook_attach)))
	ref_one(nameof(source_hoist))

/// The native drop's actor and arguments, handed over by the engine (drag_onto(), code/engine/lifeforms/input.dm).
/obj/effect/hoist_hook/proc/drop_input(datum/act/input/A) as text
	detach_with_actor(A.actor, A.over)
	return INPUT_FALLTHROUGH

/obj/effect/hoist_hook/proc/detach_with_actor(mob/user, atom/dest) as null
	if(!Adjacent(user) || !dest.Adjacent(user)) return // carried over from the default proc

	if (user.incapacitated())
		to_chat(user, span_notice("You can't do that while incapacitated."))
		return

	// Who may unhook is what the actor can do (a tool user's hands, a borg's manipulators), not what kind of mob it is.
	if (!user.IsAdvancedToolUser())
		to_chat(user, span_notice("You stare cluelessly at \the [src]."))
		return

	if (!source_hoist().hoistee())
		return
	if (!isturf(dest))
		return
	if (!dest.Adjacent(source_hoist().hoistee()))
		return

	source_hoist().check_consistency()

	var/turf/desturf = dest
	source_hoist().hoistee().forceMove(desturf)
	act_message(user, null, MSG_SELF(span_danger("You detach \the [source_hoist().hoistee()] from the hoist clamp.")), \
		MSG_OTHERS(span_danger("%U% detaches \the [source_hoist().hoistee()] from the hoist clamp.")), \
		MSG_BLIND(span_danger("You hear something unclamp.")), chat_type = MESSAGE_TYPE_INFO)
	source_hoist().release_hoistee()

// This will handle mobs unbuckling themselves.
/obj/effect/hoist_hook/unbuckle_mob(mob/living/buckled_mob, force = FALSE as num)
	. = ..()
	if (. && !QDELETED(source_hoist()))
		var/mob/M = .
		rel_clear(source_hoist(), nameof(/obj/structure/hoist::hoistee))
		M.fall()

/obj/structure/hoist
	icon = 'icons/obj/hoists.dmi'
	icon_state = "hoist_base"
	var/broken = 0 as num
	density = FALSE
	anchored = TRUE
	name = "hoist"
	desc = "A manual hoist, uses a clamp and pulley to hoist things."
	var/tmp/atom/movable/hoistee
	var/movedir = UP as num|null
	var/obj/effect/hoist_hook/source_hook

CAPABILITIES(/obj/structure/hoist)
	silicon_hand(robots = TRUE)
	owns_one(nameof(source_hook), /obj/effect/hoist_hook)
	param(nameof(dir), pos = 1, apply = PROC_REF(hang_hook))
	on_notice(/datum/notice/hit/explosion, then(PROC_REF(hoist_blast_break)))
	op("hand", hand(), ungated(), label("Use"), when(req_actor_kind(list(/mob/living/carbon/human, /mob/living/silicon))), begins(PROC_REF(hoist_begins)), wait(PROC_REF(hoist_time)), then(PROC_REF(interaction_hand)))
	op("hoist_verb_collapse", inputs(hand(), menu()), answers(INTENT_TOGGLE), label("Collapse Hoist"), when(req_actor_kind(list(/mob/living/carbon/human, /mob/living/silicon))), needs(req_adjacent(), req_capable()), then(PROC_REF(hoist_verb_collapse)))
	ref_one(nameof(hoistee))

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm). The hoist hangs its hook on the side it faces.
/obj/structure/hoist/proc/hang_hook(ndir) as null
	var/turf/newloc = get_step(src, dir)
	rel_set(src, nameof(source_hook), new /obj/effect/hoist_hook(newloc))
	rel_set(source_hook, nameof(source_hook.source_hoist), src)

// whatever hangs from the hoist is released.
/obj/structure/hoist/on_destroy(force as num)
	if(hoistee())
		release_hoistee()
	..()

/obj/structure/hoist/proc/check_consistency() as null
	if (!hoistee())
		return
	if (hoistee().z != source_hook.z)
		release_hoistee()
		return

/obj/structure/hoist/proc/release_hoistee() as null
	if(ismob(hoistee()))
		source_hook.unbuckle_mob(hoistee())
	else
		hoistee().set_anchored(FALSE)
	rel_clear(src, nameof(hoistee))
	set_layer(NORMAL_LAYER)

/obj/structure/hoist/proc/break_hoist() as null
	if(broken)
		return
	broken = 1
	desc += " It looks broken, and the clamp has retracted back into the hoist. Seems like you'd have to re-deploy it to get it to work again."
	if(hoistee())
		release_hoistee()
	rel_clear(src, nameof(source_hook))

/// A hoist that survives a heavy blast is broken by it.
/obj/structure/hoist/proc/hoist_blast_break(datum/notice/hit/explosion/A) as null
	var/datum/notice/hit/explosion/N = A
	var/datum/damage_packet/packet = N.packet
	if(packet.severity <= 2 && !broken)
		break_hoist()

/// A hit on the hook wrenches the hoist; it breaks more often the closer the blast (the hook itself takes nothing).
/obj/effect/hoist_hook/proc/hook_blast_break(datum/act/hit/explosion/A) as num
	var/datum/damage_packet/packet = A.packet
	if(prob(100 / packet.severity))
		source_hoist().break_hoist()
	return OP_OK

/// Requirement: TRUE, or why this user can't work the hoist. Non-humanoids are turned away silently by the effect.
/obj/structure/hoist/proc/can_work_hoist(mob/living/user, atom/target, obj/item/held) as num|text
	if(user.incapacitated())
		return "you can't do that while incapacitated"
	if(!user.IsAdvancedToolUser())
		return "you stare cluelessly at it"
	if(broken)
		return "the hoist is broken"
	return TRUE

/// Requirement: TRUE, or why the hoist can't be collapsed now.
/obj/structure/hoist/proc/can_collapse(mob/user, atom/target, obj/item/held) as num|text
	if(isobserver(user) || user.incapacitated())
		return TRUE
	if(!user.IsAdvancedToolUser())
		return "you stare cluelessly at it"
	if(hoistee())
		return "you cannot collapse the hoist with [hoistee()] attached"
	return TRUE

/// Old attack_hand.

/// The hoisted thing's size: how heavy the lift is.
/obj/structure/hoist/proc/hoistee_size() as num
	if(isliving(hoistee()))
		var/mob/living/M = hoistee()
		return MOB_EFFECTIVE_CLASS(M)
	if(isobj(hoistee()))
		var/obj/O = hoistee()
		return O.w_class
	return 0

/// How long the lift takes: a second per four sizes of the hoisted thing; a refusal, a switch of direction and an empty clamp are answered at once.
/obj/structure/hoist/proc/hoist_time(datum/act/op/A) as num
	if(can_work_hoist(A.actor, src, A.held) != TRUE || !can_move_dir(movedir) || !hoistee())
		return 0
	return (1 SECONDS) * hoistee_size() / 4

/obj/structure/hoist/proc/hoist_begins(datum/act/op/A) as /list /*returns: list(text)*/
	var/movtext = movedir == UP ? "raise" : "lower"
	return msg_text(span_notice("You begin to [movtext] \the [hoistee()]!"), span_notice("%U% begins to [movtext] \the [hoistee()]!"), span_notice("You hear the sound of a crank."))

/obj/structure/hoist/proc/interaction_hand(datum/act/op/A) as num
	var/refusal = can_work_hoist(A.actor, src, A.held)
	if(refusal != TRUE)
		if(istext(refusal))
			to_chat(A.actor, span_warning(refusal))
		return OP_DECLINE
	var/mob/user = A.actor

	var/can = can_move_dir(movedir)
	var/movtext = movedir == UP ? "raise" : "lower"
	if (!can) // If you can't...
		movedir = movedir == UP ? DOWN : UP // switch directions!
		to_chat(user, span_notice("You switch the direction of the pulley."))
		return OP_OK

	if (!hoistee())
		act_message(user, null, MSG_SELF(span_notice("You begin to [movtext] the clamp.")), \
			MSG_OTHERS(span_notice("%U% begins to [movtext] the clamp.")), \
			MSG_BLIND(span_notice("You hear the sound of a crank.")))
		move_dir(movedir, 0)
		return OP_OK

	check_consistency()
	move_dir(movedir, 1)
	return OP_OK

/obj/structure/hoist/proc/collapse_kit() as null
	replace_with(src, /obj/item/hoist_kit)

/// Old Collapse Hoist verb.

/obj/structure/hoist/proc/hoist_verb_collapse(datum/act/op/A) as num
	var/refusal = can_collapse(A.actor, src, A.held)
	if(refusal != TRUE)
		if(istext(refusal))
			to_chat(A.actor, span_warning(refusal))
		return OP_DECLINE
	var/mob/user = A.actor
	if (isobserver(user) || user.incapacitated())
		return
	collapse_kit()

/obj/structure/hoist/proc/can_move_dir(direction as num) as num
	var/turf/dest = direction == UP ? GetAbove(source_hook) : GetBelow(source_hook)
	switch(direction)
		if (UP)
			if (!isopenspace(dest)) // can't move into a solid tile
				return 0
			if (source_hook in get_step(src, dir)) // you don't get to move above the hoist
				return 0
		if (DOWN)
			if (!isopenspace(get_turf(source_hook))) // can't move down through a solid tile
				return 0
	if (!dest) // can't move if there's nothing to move to
		return 0
	return 1

/obj/structure/hoist/proc/move_dir(direction as num, ishoisting as num) as num
	var/can = can_move_dir(direction)
	if (!can)
		return 0
	var/turf/move_dest = direction == UP ? GetAbove(source_hook) : GetBelow(source_hook)
	source_hook.forceMove(move_dest)
	if (!ishoisting)
		return 1
	hoistee().hoist_act(move_dest)
	return 1

/atom/movable/proc/hoist_act(turf/dest) as num
	forceMove(dest)
	return TRUE

#undef NORMAL_LAYER

/// Accessor for the hoistee var.
/obj/structure/hoist/proc/hoistee() as /atom/movable
	return hoistee

/// Accessor for the source_hoist var.
/obj/effect/hoist_hook/proc/source_hoist() as /obj/structure/hoist
	return source_hoist
