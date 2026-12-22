// Forms: one character, one mob, many shapes. See doc/mob_life_architecture.md §6.2.
//
// The character mob never leaves the world. /datum/forms (owned by the mob's `character_forms` var) holds the
// current /datum/form (human, protean blob, promethean blob). Switching form
// swaps the datum and redraws the appearance; health, reagents, mind, bellies,
// languages and OOC notes stay where they are because nothing changes mobs.
//
// Per-character state (blob style, the protean rig) lives on the forms datum and
// its form instances, never on the species datum.

/mob/living/carbon/human/var/datum/forms/character_forms
// Form type -> this character's form instance; `current` is one of them.

/mob/living/carbon/human/proc/get_forms() as /datum/forms
	return character_forms

/// Gives the character a forms datum of `forms_type` unless it already has one.
/mob/living/carbon/human/proc/add_forms(forms_type /*: path */ = /datum/forms) as /datum/forms
	if(!character_forms)
		rel_set(src, nameof(character_forms), new forms_type(src))
	return character_forms

/// Removes the character's forms datum if it is of `forms_type` (or a subtype).
/mob/living/carbon/human/proc/remove_forms(forms_type /*: path */ = /datum/forms) as null
	if(istype(character_forms, forms_type))
		rel_clear(src, nameof(character_forms))

/// The form the character is currently wearing, or null for ordinary humans.
/mob/living/carbon/human/proc/current_form() as /datum/form
	var/datum/forms/F = get_forms()
	return F?.current

/datum/forms
	/// The character wearing these forms.
	var/mob/living/carbon/human/owner
	/// Form type -> instance. The instances hold this character's form data.
	var/list/forms //: list(path = /datum/form)
	/// The form being worn right now. Never null while attached.
	var/datum/form/current
	/// What the current form shows instead of the body (the human's draw shows these while TRAIT_FORM_HIDES_BODY holds).
	var/list/form_overlays //: list(/image)
	/// holder_type the mob had before a form replaced it.
	var/prior_holder_type //: path|null
	/// A switch is in progress (re-entrancy guard).
	var/switching = FALSE as num
	/// Resting state the current appearance was drawn for.
	var/drawn_resting = FALSE as num


CAPABILITIES(/datum/forms)
	ref_one(nameof(owner), /mob/living/carbon/human)
	ref_one(nameof(current), /datum/form)
	owns_many(nameof(forms))

/// Form types this character can take, first one is the starting form.
TYPE_TABLE_DECLARE(/datum/forms, get_form_types, list(/datum/form/human))

/datum/forms/New(mob/living/carbon/human/H)
	..()
	if(!ishuman(H))
		log_runtime("FORMS: forms datum created for a non-human ([H]).")
		return
	rel_set(src, nameof(owner), H)
	rel_take_all(src, nameof(forms))
	var/list/types /*: list(path /datum/form/human|path /datum/form/promethean_blob|path /datum/form/protean_blob) */ = TYPE_TABLE_GET(src, get_form_types)
	for(var/form_type in types)
		rel_add(src, nameof(forms), new form_type(), form_type)
	rel_set(src, nameof(current), forms[types[1]])
	attach()

/// Joins the owner (was RegisterWithParent).
/datum/forms/proc/attach() as null
	var/mob/living/carbon/human/H = owner
	prior_holder_type = H.holder_type
	seq_extra_add(H, /datum/sequence/life, src)
	current.on_enter(src, H)
	H.body?.sync_form_factors()

/// Leaves the owner (was UnregisterFromParent).
/datum/forms/proc/detach() as null
	var/mob/living/carbon/human/H = owner
	seq_extra_remove(H, /datum/sequence/life, src)
	if(current)
		current.on_exit(src, H)
	H.body?.sync_form_factors()
	clear_form_appearance(H)
	remove_trait(H, TRAIT_FORM_HIDES_BODY, FORM_TRAIT)
	H.set_holder_type(prior_holder_type)

// its form mobs are deleted after it detaches.
/datum/forms/on_destroy(force as num)
	if(owner)
		detach()
	..()

/// Is the character wearing a form of this type (or a subtype)?
/datum/forms/proc/is_form(form_type /*: path */) as num
	return istype(current, form_type)

/// Switch to `form_type`. Instant: callers that want a channel do their
/// do_after first. Returns TRUE if the form changed.
/datum/forms/proc/set_form(form_type /*: path */, silent = FALSE as num) as num
	var/datum/form/next = forms?[form_type]
	if(!next || next == current || switching)
		return FALSE
	var/mob/living/carbon/human/H = owner
	switching = TRUE
	var/datum/form/old = current
	old.on_exit(src, H)
	rel_set(src, nameof(current), next)
	next.on_enter(src, H)
	H.body?.sync_form_factors()
	if(!silent)
		next.announce_enter(H)
	refresh_appearance()
	H.update_transform(TRUE)
	H.update_canmove()
	PUBLISH_CHANGE(H, MOB_KEY_FORM) // the forms life step follows the new form's upkeep
	switching = FALSE
	log_game("FORMS: [key_name(H)] changed form [old.id] -> [next.id] at [AREACOORD(H)]")
	return TRUE

/// Redraw the current form. Human forms hand back to the ordinary body layers.
/datum/forms/proc/refresh_appearance() as null
	var/mob/living/carbon/human/H = owner
	if(QDELETED(H))
		return
	clear_form_appearance(H)
	if(current.draws_body)
		if(has_trait(H, TRAIT_FORM_HIDES_BODY))
			remove_trait(H, TRAIT_FORM_HIDES_BODY, FORM_TRAIT)
		return
	if(!has_trait(H, TRAIT_FORM_HIDES_BODY))
		add_trait(H, TRAIT_FORM_HIDES_BODY, FORM_TRAIT)
	drawn_resting = H.resting
	set_form_overlays(current.build_overlays(src, H))

/// The form's own appearance goes: the human's draw shows its body again (or the next form's overlays).
/datum/forms/proc/clear_form_appearance(mob/living/carbon/human/H) as null
	set_form_overlays(null)

/datum/forms/proc/on_life(mob/living/source) as null
	// Shapeless forms draw their own resting states.
	if(!current.draws_body && source.resting != drawn_resting)
		refresh_appearance()
	if(source.stat == DEAD)
		return
	current.on_life(src, source)

// --- Forms --------------------------------------------------------------------------

/datum/form
	var/name = "form" as text
	/// Short id for logs and serialisation.
	var/id = "form" as text
	/// FORM_FLAG_* for this form; powers list the flags they allow.
	var/form_flag = NONE as num
	/// Draw the human body and worn gear. FALSE: the form draws itself.
	var/draws_body = TRUE as num
	/// Has per-tick upkeep in on_life(); forms without it let the forms life stage sleep.
	var/ticks = FALSE as num
	/// Can hold items in its hands.
	var/has_hands = TRUE as num
	/// TREAT_REGENERATION points per tick a nanoform body may spend in this form.
	var/regeneration = 0 as num
	/// holder_type while in this form (null keeps the mob's own).
	var/holder_type //: path|null
	/// Messages and sound when entering.
	var/enter_message as text|null
	var/enter_sound as text|null

/// Verbs this form grants while worn.
TYPE_TABLE_DECLARE(/datum/form, get_form_verbs, null) //: list(path = list(text))

/datum/form/proc/on_enter(datum/forms/F, mob/living/carbon/human/H) as null
	if(!has_hands)
		H.drop_l_hand()
		H.drop_r_hand()
	if(holder_type)
		H.set_holder_type(holder_type)
	var/list/form_verbs /*: list(text) */ = TYPE_TABLE_GET(src, get_form_verbs)
	if(length(form_verbs))
		for(var/granted_path in form_verbs)
			grant(H, granted_verb(granted_path), src)

/datum/form/proc/on_exit(datum/forms/F, mob/living/carbon/human/H) as null
	if(holder_type)
		H.set_holder_type(F.prior_holder_type)
	var/list/form_verbs /*: list(text) */ = TYPE_TABLE_GET(src, get_form_verbs)
	if(length(form_verbs))
		for(var/granted_path in form_verbs)
			revoke(H, granted_verb(granted_path), src)

/datum/form/proc/announce_enter(mob/living/carbon/human/H) as null
	if(enter_message)
		act_message(H, null, others = span_infoplain(span_bold("%U%") + " [enter_message]"))
	if(enter_sound)
		playsound(H, enter_sound, 15)

/// Appearances drawn instead of the body when draws_body is FALSE.
/datum/form/proc/build_overlays(datum/forms/F, mob/living/carbon/human/H) as /list /*returns: list(/image)*/
	return null

/// One Life tick while this form is worn.
/datum/form/proc/on_life(datum/forms/F, mob/living/carbon/human/H) as null
	return

/// Common preparation for collapsing into a shapeless form: nothing can stay
/// buckled, pulled or held in a hand that no longer exists.
/datum/form/proc/release_everything(mob/living/carbon/human/H) as null
	H.handle_grasp()
	remove_micros(H, H)
	if(H?.buckled_to())
		var/atom/movable/_tmp_buck_16 = H?.buckled_to()
		_tmp_buck_16.unbuckle_mob()
	if(LAZYLEN(H?.buckled_mob_list()))
		var/list/_tmp_buck_17 = H?.buckled_mob_list()
		for(var/buckledmob in _tmp_buck_17.Copy())
			H.riding_datum?.force_dismount(buckledmob)
	var/atom/movable/H_puller = H?.pulled_by_mob()
	if(H_puller)
		H_puller.release_pull()
	H.stop_pulling()
	H.drop_l_hand()
	H.drop_r_hand()

/datum/form/human
	name = "humanoid"
	id = "human"
	form_flag = FORM_FLAG_HUMAN

/datum/form/human/announce_enter(mob/living/carbon/human/H)
	return

// --- Body-drawing hooks ---------------------------------------------------------------

// Shapeless forms scale with the mob but never rotate to lie down; they draw
// their own resting states.
/mob/living/carbon/human/update_transform(instant = FALSE as num)
	if(!has_trait(src, TRAIT_FORM_HIDES_BODY))
		return ..()
	var/matrix/M = matrix()
	var/scale_x = size_multiplier * icon_scale_x
	var/scale_y = size_multiplier * icon_scale_y
	M.Scale(scale_x, scale_y)
	M.Translate(0, 16 * (scale_y - 1))
	set_layer(MOB_LAYER)
	if(instant)
		transform = M
	else
		animate(src, transform = M, time = 3)
	client_flat_light_update(src)

/// Drop every held mob (micros in holders) the character is carrying anywhere
/// in its inventory. Doesn't handle containment cycles.
/proc/remove_micros(source /*: /atom/movable */, mob/root) as null
	for(var/obj/item/I in source)
		remove_micros(I, root)
		if(istype(I, /obj/item/holder))
			root.remove_from_mob(I)

/// Life: form upkeep, a step the forms datum contributes while attached. set_form() and stat changes wake it.
/datum/forms/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(life_trait_forms), after = list(LIFE_INPUT, "life_type_pre"), key = "life_trait_forms", reads = list(MOB_KEY_FORM), should_run = PROC_REF(life_trait_forms_due), woken_by = "set_form(); set_stat()"))

/datum/forms/proc/life_trait_forms(mob/living/carbon/human/H, datum/seq_frame/life/F) as null
	H.character_forms?.on_life(H)

/// Has work while the current form has per-tick upkeep (`ticks`) or draws itself (it follows resting).
/datum/forms/proc/life_trait_forms_due(mob/living/carbon/human/H) as num
	if(!current)
		return FALSE
	if(!current.draws_body)
		return TRUE
	return current.ticks && H.stat != DEAD
