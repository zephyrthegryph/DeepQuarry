// Swoopie port — restores the swoop_pests / swoop_trash toggles that lived
// on the deleted /datum/ai_holder/simple_mob/retaliate/swoopie subtype.
//
// The settings live on the mob itself now. The change_settings op toggles
// them; a custom target selector consults them when picking a target.

/mob/living/simple_mob/vore/aggressive/corrupthound/swoopie
	/// Do we go after living pests?
	var/swoop_pests = FALSE as num
	/// Do we go after trash and junk?
	var/swoop_trash = FALSE as num

TYPE_TABLE(/mob/living/simple_mob/vore/aggressive/corrupthound/swoopie, get_ai_target_selectors, list( \
		/datum/target_selector/swoopie_filter, \
		/datum/target_selector/closest, \
	))

// Custom target selector — filters visible_hostiles by the swoop toggles, and
// optionally pulls trash items into consideration as targets.
/datum/target_selector/swoopie_filter

/datum/target_selector/swoopie_filter/select(datum/ai_brain/brain, list/candidates /*: list(/mob/living) */)
	if(!length(candidates))
		return null
	var/mob/living/simple_mob/vore/aggressive/corrupthound/swoopie/SW = brain.holder
	var/datum/target_selector/closest_selector = get_selector(/datum/target_selector/closest)
	if(!istype(SW))
		return closest_selector.select(brain, candidates)
	var/list/filtered /*: list(/mob/living|/obj/item/trash) */ = list()
	for(var/mob/living/M as anything in candidates)
		if(!SW.swoop_pests)
			continue
		filtered += M
	if(SW.swoop_trash)
		for(var/obj/item/trash/T in exterior_seen(brain.vision_range, SW))
			filtered += T
	if(!length(filtered))
		return null
	return closest_selector.select(brain, filtered)

// Its owner's allies set the toggles with the swoopie's change_settings op (the Inspect tab's actions), while no player controls it: a controlled
// swoopie picks its own targets.

/// Whether the swoopie offers its settings to `A.actor`: someone else, and no player is in it.
/mob/living/simple_mob/vore/aggressive/corrupthound/swoopie/proc/settings_offered(datum/act/op/A) as num
	return A.actor != src && !ckey

/// Requirement: it listens only to an ally, and only while its brain runs it.
/mob/living/simple_mob/vore/aggressive/corrupthound/swoopie/proc/settings_ready(datum/act/op/A) as text
	return (ai_brain && IIsAlly(A.actor)) ? null : span_warning("\The [src] does not respond to your input.")

/mob/living/simple_mob/vore/aggressive/corrupthound/swoopie/proc/change_settings_op(datum/act/op/A) as num
	var/mob/user = A.actor
	switch(A.step_value("setting"))
		if("Swoop Pests")
			swoop_pests = !swoop_pests
			to_chat(user, "You press a button on \the [src], [swoop_pests ? "" : "de"]activating its pest seeking routines!")
		if("Swoop Trash")
			swoop_trash = !swoop_trash
			to_chat(user, "You press a button on \the [src], [swoop_trash ? "" : "de"]activating its trash seeking routines!")
		else
			return OP_FAILED
	log_input("Input: [key_name(user)] set [src] ([type]): pests [swoop_pests], trash [swoop_trash].")
	ai_brain?.invalidate_selection()
	SStgui.update_uis(src)
	return OP_OK

/datum/prompt/choice/swoopie_settings
	timeout = 0
	recheck_on_open = TRUE
