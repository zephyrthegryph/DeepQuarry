// Procs for living mobs based around mob transformation. Initially made for the mouseray, they are now used in various other places and the main procs are now called from here.

/mob/living/proc/tf_into(A /*: /atom/movable */, allow_emotes = FALSE as num, object_name as text) as null
	if(isliving(A))
		var/mob/living/M = A
		transform_into_mob(M, FALSE)
		return
	if(isitem(A))
		if(!object_name)
			object_name = name
		var/obj/item/I = A
		I.inhabit_item(src, object_name, src, allow_emotes)
		var/mob/living/possessed_voice = I.possessed_voice
		STATE_SET(I, item_misc, trash_eatable, pref_allowed(src, null, PREF_DEVOUR))
		I.set_unacidable(!pref_allowed(src, null, PREF_DIGEST))
		forceMove(possessed_voice)

/mob/living/proc/mob_belly_transfer(mob/living/M) as null
	for(var/obj/belly/B as anything in M.vore_organs)
		B.forceMove(src)
		rel_set(B, nameof(B.owner), src)
		rel_move(M, nameof(M.vore_organs), src, nameof(vore_organs), B)

/mob/living/proc/transfer_mob_identity(mob/living/new_mob) as null
	own_clear(new_mob, nameof(new_mob.vore_organs), OWN_DELETE)
	new_mob.name = src.name
	new_mob.set_real_name(src.real_name)
	for(var/lang in src.languages)
		new_mob.include_languages(lang)
	src.copy_vore_prefs_to_mob(new_mob)
	set_vore_selected(new_mob, vore_selected_of(src))
	if(ishuman(src))
		var/mob/living/carbon/human/H = src
		if(ishuman(new_mob))
			var/mob/living/carbon/human/N = new_mob
			N.set_gender(H.gender)
			N.set_identifying_gender(H.identifying_gender)
		else
			new_mob.set_gender(H.gender)
	else
		new_mob.set_gender(src.gender)
		if(ishuman(new_mob))
			var/mob/living/carbon/human/N = new_mob
			N.set_identifying_gender(src.gender)

	new_mob.mob_belly_transfer(src)
	new_mob.set_nutrition(nutrition_of(src))

	src.soulgem?.transfer_self(new_mob)

/// The player in this transformed form goes back to its original body
/// (tf_mob_holder) through its mind, binding its identity there again.
/mob/living/proc/return_player_to_tf_holder(reason as text) as num
	if(!tf_mob_holder)
		return FALSE
	return move_player(src, tf_mob_holder, "[reason] (reverted from [src] to [tf_mob_holder])")

/mob/living/proc/revert_mob_tf() as null
	if(!tf_mob_holder)
		return
	var/mob/living/ourmob = tf_mob_holder
	if(soulgem) //Should always be the case, but...Safety. Done here first
		soulgem.transfer_self(ourmob)
	if(ourmob.loc != src)
		if(isnull(ourmob.loc))
			to_chat(src,span_notice("You have no body."))
			rel_set(src, nameof(tf_mob_holder), null)
			return
		if(istype(ourmob.loc, /mob/living)) //Check for if body was transformed
			ourmob = ourmob.loc
		if(ourmob.ckey)
			if(ourmob.tf_mob_holder && ourmob.tf_mob_holder == src)
				//Body Swap
				var/datum/mind/ourmind = src.mind
				var/datum/mind/theirmind = ourmob.mind
				ourmob.ghostize()
				src.ghostize()
				rel_clear(ourmob, nameof(ourmob.mind))
				rel_clear(src, nameof(mind))
				rel_clear(ourmind, nameof(ourmind.current))
				rel_clear(theirmind, nameof(theirmind.current))
				transfer_mind(ourmind, ourmob, "mob transform body swap with [src]", force = TRUE)
				transfer_mind(theirmind, src, "mob transform body swap with [ourmob]", force = TRUE)
				rel_set(ourmob, nameof(ourmob.tf_mob_holder), null)
				rel_set(src, nameof(tf_mob_holder), null)
			else
				to_chat(src,span_notice("Your body appears to be in someone else's control."))
			return
		move_player(src, ourmob, "reverted mob transform from [src]")
		rel_set(src, nameof(tf_mob_holder), null)
		return
	new /obj/effect/effect/teleport_greyscale(src.loc)
	//legacy ai_holder.set_stance(STANCE_SLEEP) removed; brain auto-sleeps
	// when the mob's stat changes via its /datum/notice/mob_statchange handler.
	return_player_to_tf_holder("reverted mob transform")
	rel_set(src, nameof(tf_mob_holder), null)
	var/turf/get_dat_turf = get_turf(src)
	ourmob.forceMove(get_dat_turf)
	ourmob.forceMove(get_dat_turf)
	if(!tf_form_mind_of(src))
		set_vore_selected(ourmob, vore_selected_of(src))
		set_vore_selected(src, null)
		ourmob.mob_belly_transfer(src)

	seq_run_frame_now(ourmob, /datum/sequence/life)

	if(ishuman(src))
		for(var/obj/item/W in contents_of(src))
			if(istype(W, /obj/item/implant/backup) || istype(W, /obj/item/nif))
				continue
			src.drop_from_inventory(W)

	if(tf_form_of(src) == ourmob)
		if(tf_form_mind_of(src))
			transfer_mind(tf_form_mind_of(src), src, "returned to shapeshift form [src]", STATE_GET(src, living_misc, tf_form_holds_key))
			set_tf_form_mind(src, null)
		set_tf_form(ourmob, src)
		src.forceMove(ourmob)
	else
		replaced_by(src)

/// Continuous only for a transformed mob holding its original body.
/mob/living/proc/life_tf_holder_due() as /mob/living
	return src.tf_mob_holder

/// Links life and death between a transformed mob and the body it holds.
/mob/living/proc/life_tf_holder(datum/seq_frame/life/F) as null
	if(!src.tf_mob_holder)
		return
	if(src.tf_mob_holder.loc != src) return // Prevent bodyswapped creatures having their life linked
	if(src.stat != src.tf_mob_holder.stat)
		if(src.stat == DEAD)
			src.tf_mob_holder.death(FALSE, null)
		if(src.tf_mob_holder.stat == DEAD)
			src.death()

/mob/living/proc/copy_vore_prefs_to_mob(mob/living/new_mob) as null
	//For primarily copying vore preference settings from a carbon mob to a simplemob
	//It can be used for other things, but be advised, if you're using it to put a simplemob into a carbon mob, you're gonna be overriding a bunch of prefs

	new_mob.share_identity(identity()) // the character's OOC notes, by reference
	new_mob.set_appendage_color(living_rules_of(src).appendage_color)
	STATE_SET(new_mob, vore_fx, appendage_alt_setting, STATE_GET(src, vore_fx, appendage_alt_setting))

	record_copy(new_mob.vore_prefs, vore_prefs)
	STATE_SET(new_mob, spont_belly, spont_belly_rear, STATE_GET(src, spont_belly, spont_belly_rear))
	STATE_SET(new_mob, spont_belly, spont_belly_left, STATE_GET(src, spont_belly, spont_belly_left))
	STATE_SET(new_mob, spont_belly, spont_belly_front, STATE_GET(src, spont_belly, spont_belly_front))
	STATE_SET(new_mob, spont_belly, spont_belly_right, STATE_GET(src, spont_belly, spont_belly_right))
	STATE_SET(new_mob, movable_misc, autotransferable, STATE_PEEK(src, movable_misc, autotransferable))

// Requires a /mob/living type path for transformation. Returns the new mob on success, null in all other cases.
// Just handles mob TF right now, but maybe we'll want to do something similar for items in the future.
/mob/living/proc/transform_into_mob(mob/living/new_form, pref_override = FALSE as num, revert = FALSE as num, shapeshifting = FALSE as num) as /mob/living
	if(!src.mind)
		return
	if(!pref_allowed(src, null, PREF_TRANSFORM) && !pref_override)
		return
	if(src.tf_mob_holder) //If we're already transformed
		if(revert)
			revert_mob_tf()
			return
		else
			return
	else
		if(src.stat == DEAD)
			return
		if(!ispath(new_form, /mob/living) && !ismob(new_form))
			return
		var/mob/living/new_mob
		if(shapeshifting && tf_form_of(src))
			new_mob = tf_form_of(src)
			grant(new_mob, granted_verb(/mob/living/proc/shapeshift_form), new_mob)
			set_tf_form(new_mob, src)
			new_mob.forceMove(src.loc)
			act_message(src, null, others = span_warning("%U% twists and contorts, shapeshifting into a different form!"))
			if(new_mob.ensure_mind())
				set_tf_form_mind(new_mob, new_mob.mind)
				STATE_SET(new_mob, living_misc, tf_form_holds_key, new_mob.key == new_mob.mind.key)
		else
			if(isliving(new_form))
				new_mob = new_form
			else
				new_mob = new new_form(get_turf(src))

		if(new_mob && isliving(new_mob))
			new_mob.set_faction(mob_rules_of(src).faction)
			if(istype(new_mob, /mob/living/simple_mob))
				var/mob/living/simple_mob/S = new_mob
				if(!S.voremob_loaded)
					S.init_vore(TRUE)
			new /obj/effect/effect/teleport_greyscale(src.loc)
			if(!new_mob.ckey)
				transfer_mob_identity(new_mob)

			// The player wears the new form: the mind moves, the character's
			// identity is shared (not bound) so the form keeps its own body.
			var/datum/mind/form_mind = tf_form_mind_of(new_mob)
			move_player(src, new_mob, "transformed into [new_mob]", share = TRUE)
			if(form_mind)
				transfer_mind(form_mind, src, "displaced from shapeshift form [new_mob] into [src]", STATE_GET(new_mob, living_misc, tf_form_holds_key))
			//legacy ai_holder state transfer between original and TF'd mob
			// no longer needed; modern brain spawns fresh on the new mob.
			forceMove(new_mob)
			src.forceMove(new_mob)
			rel_set(new_mob, nameof(new_mob.tf_mob_holder), src)
			return new_mob

// Used to check if THIS MOB has been transformed into a different mob, as only the NEW mob uses tf_mob_holder.
// Necessary in niche cases where a proc interacts with the old body and needs to know it's been transformed (such as transforming into a mob then dying in virtual reality).
// Use this if you cannot use the tf_mob_holder var. Returns TRUE if transformed, FALSE if not.
/mob/living/proc/tfed_into_mob_check() as num
	if(loc && isliving(loc))
		var/mob/living/M = loc
		if(istype(M) && M.tf_mob_holder && (M.tf_mob_holder == src))
			return TRUE
		else
			return FALSE
	else
		return FALSE

/mob/living/proc/shapeshift_form() as null
	set name = "Shapeshift Form"
	set desc = "Shape shift between set mob forms. (Requires a spawned mob to be varedited into the user's tf_form var as mob reference.)"
	if(!istype(tf_form_of(src), /mob/living))
		to_chat(src, span_notice("No shapeshift form set. (Requires a spawned mob to be varedited into the user's tf_form var as mob reference.)"))
		return
	else
		transform_into_mob(tf_form_of(src), TRUE, TRUE, TRUE)

/mob/living/set_dir(new_dir /*: num */)
	. = ..()
	if(size_multiplier != 1 || icon_scale_x != 1 && center_offset > 0)
		update_transform(TRUE)
