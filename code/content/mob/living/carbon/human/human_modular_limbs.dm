/**
 * A system for easily and quickly removing your own bodyparts, with a view towards
 * swapping them out for new ones, or just doing it as a party trick to horrify an
 * audience. Current implementation only supports robolimbs and uses a modular_bodypart
 * value on the manufacturer datum, but I have tried to keep it generic for future work.
 * PS. jesus christ this was meant to be a half an hour port
 */

// External organ procs:
// Does this bodypart count as a modular limb, and if so, what kind?
/obj/item/organ/external/proc/get_modular_limb_category() as num
	. = MODULAR_BODYPART_INVALID
	if(is_robotic() && model)
		var/datum/robolimb/manufacturer = GLOB.all_robolimbs[model]
		if(!isnull(manufacturer?.modular_bodyparts))
			. = manufacturer.modular_bodyparts

// Checks if a limb could theoretically be removed.
// Note that this does not currently bother checking if a child or internal organ is vital.
/obj/item/organ/external/proc/can_remove_modular_limb(mob/living/carbon/human/user) as num
	if(vital || cannot_amputate)
		return FALSE
	var/bodypart_cat = get_modular_limb_category()
	if(bodypart_cat == MODULAR_BODYPART_CYBERNETIC)
		if(!parent_organ)
			return FALSE
		var/obj/item/organ/external/parent = user?.get_organ(parent_organ)
		if(!parent || parent.get_modular_limb_category(user) < MODULAR_BODYPART_CYBERNETIC)
			return FALSE
	. = (bodypart_cat != MODULAR_BODYPART_INVALID)

// Note that this proc is checking if the organ can be attached -to-, not attached itself.
/obj/item/organ/external/proc/can_attach_modular_limb_here(mob/living/carbon/human/user) as num
	var/list/limb_data = user?.species?.has_limbs[organ_tag]
	if(islist(limb_data) && limb_data["has_children"] > 0)
		. = (length(children) < limb_data["has_children"])

/obj/item/organ/external/proc/can_be_attached_modular_limb(mob/living/carbon/user) as num
	var/bodypart_cat = get_modular_limb_category()
	if(bodypart_cat == MODULAR_BODYPART_INVALID)
		return FALSE
	if(!parent_organ)
		return FALSE
	var/obj/item/organ/external/parent = user?.get_organ(parent_organ)
	if(!parent)
		return FALSE
	if(!parent.can_attach_modular_limb_here(user))
		return FALSE
	if(bodypart_cat == MODULAR_BODYPART_CYBERNETIC && parent.get_modular_limb_category(src) < MODULAR_BODYPART_CYBERNETIC)
		return FALSE
	return TRUE

// Checks if an organ (or the parent of one) is in a fit state for modular limb stuff to happen.
/obj/item/organ/external/proc/check_modular_limb_damage(mob/living/carbon/human/user) as num
	. =  damage >= min_broken_damage || is_fractured() || is_stump() // can't use is_broken() as the limb has ORGAN_CUT_AWAY

// Human mob procs:
// Checks the organ list for limbs meeting a predicate. Way overengineered for such a limited use
// case but I can see it being expanded in the future if meat limbs or doona limbs use it.
/mob/living/carbon/human/proc/get_modular_limbs(return_first_found = FALSE as num, validate_proc /*: /proc|text */) as /list /*returns: list(/obj/item/organ/external)*/
	PROC_SLOT(validate_proc)
	for(var/obj/item/organ/external/E in organs)
		if(!validate_proc || PLANNED_CALL(E, validate_proc)(src) > MODULAR_BODYPART_INVALID)
			LAZYADD(., E)
			if(return_first_found)
				return
	// Prune children so we can't remove every individual component of an entire prosthetic arm
	// piece by piece. Technically a circular dependency here would remove the limb entirely but
	// if there's a parent whose child is also its parent, there's something wrong regardless.
	for(var/obj/item/organ/external/E in .)
		if(length(E.children))
			. -= E.children

/// The Attach Limb menu entry shows on yourself while you could attach a modular limb somewhere.
/mob/living/carbon/human/proc/attach_limb_ready(datum/act/op/A) /*returns: path*/
	for(var/obj/item/organ/external/E in organs)
		if(E.can_attach_modular_limb_here(src) > MODULAR_BODYPART_INVALID)
			return null
	return MSG(req_silent)

/// The Remove Limb menu entry shows on yourself while you have a modular limb that can come off.
/mob/living/carbon/human/proc/detach_limb_ready(datum/act/op/A) /*returns: path*/
	for(var/obj/item/organ/external/E in organs)
		if(E.can_remove_modular_limb(src) > MODULAR_BODYPART_INVALID)
			return null
	return MSG(req_silent)

// Proc helper for attachment verb.
/mob/living/carbon/human/proc/check_can_attach_modular_limb(obj/item/organ/external/E) as num
	if(!COOLDOWN_FINISHED(cooldowns_view(src), last_special) || get_active_hand() != E)
		return FALSE
	if(incapacitated() || restrained())
		to_chat(src, span_warning("You can't do that in your current state!"))
		return FALSE
	if(QDELETED(E) || !istype(E))
		to_chat(src, span_warning("You are not holding a compatible limb to attach."))
		return FALSE
	if(!E.can_be_attached_modular_limb(src))
		to_chat(src, span_warning("\The [E] cannot be attached to your current body."))
		return FALSE
	if(E.get_modular_limb_category() <= MODULAR_BODYPART_INVALID)
		to_chat(src, span_warning("\The [E] cannot be attached by your own hand."))
		return FALSE
	var/install_to_zone = E.organ_tag
	if(!isnull(get_organ(install_to_zone)))
		to_chat(src, span_warning("There is already a limb attached at that part of your body."))
		return FALSE
	if(E.check_modular_limb_damage(src))
		to_chat(src, span_warning("\The [E] is too damaged to be attached."))
		return FALSE
	var/obj/item/organ/external/parent = E.parent_organ && get_organ(E.parent_organ)
	if(!parent)
		to_chat(src, span_warning("\The [E] needs an existing limb to be attached to."))
		return FALSE
	if(parent.check_modular_limb_damage(src))
		to_chat(src, span_warning("Your [parent.name] is too damaged to have anything attached."))
		return FALSE
	return TRUE

// Proc helper for detachment verb.
/mob/living/carbon/human/proc/check_can_detach_modular_limb(obj/item/organ/external/E) as num
	if(!COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return FALSE
	if(incapacitated() || restrained())
		to_chat(src, span_warning("You can't do that in your current state!"))
		return FALSE
	if(!istype(E) || QDELETED(src) || QDELETED(E) || E.owner != src || E.loc != src)
		return FALSE
	if(E.check_modular_limb_damage(src))
		to_chat(src, span_warning("That limb is too damaged to be removed!"))
		return FALSE
	var/obj/item/organ/external/parent = E.parent_organ && get_organ(E.parent_organ)
	if(!parent)
		return FALSE
	if(parent.check_modular_limb_damage(src))
		to_chat(src, span_warning("Your [parent.name] is too damaged to detach anything from it."))
		return FALSE
	return (E in get_modular_limbs(return_first_found = FALSE, validate_proc = /obj/item/organ/external/proc/can_remove_modular_limb))

// Verbs below:
// Add or remove robotic limbs; the menu entries show by attach_limb_ready() and detach_limb_ready() above.
/mob/living/carbon/human/proc/attach_limb_chosen(datum/act/op/A) as num
	var/obj/item/organ/external/E = get_active_hand()
	if(!check_can_attach_modular_limb(E))
		return OP_FAILED
	perform_op(src, src, "attach_limb", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("limb" = E))
	return OP_OK

/mob/living/carbon/human/proc/attach_limb_verb_human_done(datum/act/op/A) as num
	var/obj/item/organ/external/E = A.arg("limb")
	if(!check_can_attach_modular_limb(E))
		return FALSE

	STATE_SET(src, cooldowns, last_special, world.time + (2 SECONDS))
	drop_from_inventory(E)
	E.replaced(src)

	// Reconnect the organ and children as normally this is done with surgery.
	E.set_status(E.status & ~ORGAN_CUT_AWAY)
	for(var/obj/item/organ/external/child in E.children)
		child.set_status(child.status & ~ORGAN_CUT_AWAY)

	act_message(src, null, MSG_SELF(span_notice("You attach %I% to your body!")), MSG_OTHERS(span_notice("%U% attaches %I% to %THEIR% body!")), item = E)
	return TRUE

/// The limbs the Remove Limb question offers.
/mob/living/carbon/human/proc/detach_limb_choices(datum/act/op/A) as /list /*returns: list(/obj/item/organ/external)*/
	return get_modular_limbs(return_first_found = FALSE, validate_proc = /obj/item/organ/external/proc/can_remove_modular_limb)

/mob/living/carbon/human/proc/detach_limb_menu_chosen(datum/act/op/A) as num
	var/obj/item/organ/external/E = A.step_value("limb")
	if(!istype(E))
		return OP_OK
	perform_op(src, src, "detach_limb", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("limb" = E))
	return OP_OK

#define DETACH_LIMB_STATE "detach_limb_state"
#define DETACH_LIMB_DAMAGE "detach_limb_damage"
#define DETACH_LIMB_PARENT_DAMAGE "detach_limb_parent_damage"

/// Re-checked on the answer: the limb can still be detached.
/datum/prompt/choice/detach_limb
	value = null //: /obj/item/organ/external|null
	title = "Limb Removal"
	question = "Which limb do you wish to detach?"
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/choice/detach_limb/recheck_extra()
	var/mob/living/carbon/human/H = answerer
	if(!istype(H) || QDELETED(H))
		return "gone"
	if(isnull(value))
		return null
	var/obj/item/organ/external/E = value
	if(!istype(E) || QDELETED(E))
		return "gone"
	if(!COOLDOWN_FINISHED(cooldowns_view(H), last_special))
		return "can't detach"
	if(H.incapacitated() || H.restrained())
		return DETACH_LIMB_STATE
	if(E.owner != H || E.loc != H)
		return "can't detach"
	if(E.check_modular_limb_damage(H))
		return DETACH_LIMB_DAMAGE
	var/obj/item/organ/external/parent = E.parent_organ && H.get_organ(E.parent_organ)
	if(!parent)
		return "can't detach"
	if(parent.check_modular_limb_damage(H))
		return DETACH_LIMB_PARENT_DAMAGE
	if(!(E in H.get_modular_limbs(return_first_found = FALSE, validate_proc = TYPE_PROC_REF(/obj/item/organ/external, can_remove_modular_limb))))
		return "can't detach"
	return null

#undef DETACH_LIMB_STATE
#undef DETACH_LIMB_DAMAGE
#undef DETACH_LIMB_PARENT_DAMAGE

/mob/living/carbon/human/proc/detach_limb_verb_human_done(datum/act/op/A) as num
	var/obj/item/organ/external/E = A.arg("limb")
	if(!check_can_detach_modular_limb(E))
		return FALSE

	STATE_SET(src, cooldowns, last_special, world.time + (2 SECONDS))
	E.removed(src)
	E.dropInto(loc)
	put_in_hands(E)
	act_message(src, null, MSG_SELF(span_notice("You detach your [E.name]!")), MSG_OTHERS(span_notice("%U% detaches %THEIR% [E.name]!")))
	return TRUE
