// The belly setup of the character creator (its Bellies tab): the open slot's bellies, edited with the Vore Panel before the character is in
// a round. There is one editor and one belly model: the creator gives the player an offstage setup body (a human dummy in no turf and no mob
// registry, owned by these preferences) whose bellies and soulcatcher are the slot's, loaded and saved with the same procs a live body uses
// (/datum/vore_preferences/proc/load_bellies_onto(), store_bellies_of()). The Vore Panel opens on it in setup mode (/datum/vore_look.setup_for).
//
// Edits change the setup body only. They reach the slot when the player saves (the tab's or the panel's Save, the creator's save), when the
// creator switches slot, and when the creator window closes; Discard (and the creator's reload) rebuilds the body from the slot. A player's
// live body in a round is never touched: it keeps its bellies until the player loads them from the slot in game, and the Vore Panel's Save
// in game still writes the live body's bellies over the slot's.

/datum/preferences
	/// The belly setup body (Bellies tab), made when the player first opens the belly editor and deleted when the creator closes. Null otherwise.
	var/tmp/mob/living/carbon/human/dummy/belly_setup_body

CAPABILITIES_PART(/datum/preferences, belly_setup)
	owns_one(nameof(belly_setup_body), /mob/living/carbon/human/dummy)

/// The vore save of the slot the creator has open (the client's), or null.
/datum/preferences/proc/belly_setup_store()
	RETURN_TYPE(/datum/vore_preferences)
	return client()?.prefs_vr

/// The setup body's Vore Panel (setup mode), or null without a setup body.
/datum/preferences/proc/belly_setup_panel()
	RETURN_TYPE(/datum/vore_look)
	return belly_setup_body?.vore_panel()

/// The setup body, made from `store` (the open slot's vore save) when there is none yet. Null without a vore save.
/datum/preferences/proc/belly_setup_ensure(datum/vore_preferences/store)
	RETURN_TYPE(/mob/living/carbon/human/dummy)
	if(!store)
		store = belly_setup_store()
	if(belly_setup_body && !QDELETED(belly_setup_body))
		return belly_setup_body
	if(!store)
		log_vore("[client_ckey]: belly setup refused, no vore save to load the slot's bellies from")
		return null
	var/mob/living/carbon/human/dummy/body = new(null)
	rel_set(src, nameof(belly_setup_body), body)
	// The default Stomach of a slot without bellies describes itself as inside the character, as it would on a live body.
	body.fully_replace_character_name(null, read_preference(/datum/preference/name/real_name) || body.real_name)
	store.load_bellies_onto(body)
	var/datum/vore_look/panel = new /datum/vore_look(body)
	link_make(body, LK_VORE_PANEL, panel)
	rel_set(panel, nameof(panel.setup_for), src)
	log_vore("[client_ckey]: belly setup body [REF(body)] made for slot [default_slot] with [length(body.vore_organs)] bell[length(body.vore_organs) == 1 ? "y" : "ies"]")
	return body

/// Opens the Vore Panel on the setup body (made first if needed) for `user`, the creator's player (a lobby mob or a mob in the round).
/datum/preferences/proc/belly_setup_open(mob/user)
	if(!user?.client || user.client != client())
		return FALSE
	if(!belly_setup_ensure())
		return FALSE
	var/datum/vore_look/panel = belly_setup_panel()
	panel.tgui_interact(user)
	log_vore("[key_name(user)] opened the belly setup of slot [default_slot]")
	return TRUE

/// Writes the setup body's bellies and soulcatcher into `store` and its file. FALSE without a setup body or when the file did not write.
/datum/preferences/proc/belly_setup_save(mob/user, datum/vore_preferences/store)
	if(!store)
		store = belly_setup_store()
	var/mob/body = belly_setup_body
	if(!body || !store)
		return FALSE
	store.store_bellies_of(body)
	if(!store.save_vore())
		log_vore("[client_ckey]: belly setup of slot [default_slot] did not save (vore save path '[store.path]')")
		if(user)
			to_chat(user, span_warning("Your bellies could not be saved to the character slot."))
		return FALSE
	belly_setup_panel()?.set_unsaved_changes(FALSE)
	log_vore("[client_ckey]: belly setup saved [length(store.belly_prefs)] bell[length(store.belly_prefs) == 1 ? "y" : "ies"] to slot [default_slot]")
	if(user)
		to_chat(user, span_notice("Bellies saved to this character slot."))
	return TRUE

/// Saves the setup body's bellies when it holds edits that are not saved yet (before a slot switch, when the creator saves or closes).
/datum/preferences/proc/belly_setup_flush(reason, datum/vore_preferences/store)
	if(!store)
		store = belly_setup_store()
	var/datum/vore_look/panel = belly_setup_panel()
	if(!panel?.unsaved_changes)
		return FALSE
	log_vore("[client_ckey]: belly setup has unsaved edits, saved ([reason])")
	return belly_setup_save(null, store)

/// Replaces the setup body's bellies with the slot's (the vore save `store` holds now): a slot switch, a reset, or the edits discarded.
/datum/preferences/proc/belly_setup_rebuild(mob/user, reason, datum/vore_preferences/store)
	if(!store)
		store = belly_setup_store()
	var/mob/body = belly_setup_body
	if(!body || !store)
		return FALSE
	store.load_bellies_onto(body)
	var/datum/vore_look/panel = belly_setup_panel()
	panel?.set_unsaved_changes(FALSE)
	if(panel)
		SStgui.update_uis(panel)
	log_vore("[client_ckey]: belly setup body rebuilt from slot [default_slot] ([reason]): [length(body.vore_organs)] bell[length(body.vore_organs) == 1 ? "y" : "ies"]")
	if(user)
		to_chat(user, span_notice("Bellies reloaded from this character slot."))
	if(length(open_tguis))
		schedule_data_push()
	return TRUE

/// The creator closed: unsaved edits are saved (like every other edit of the creator, which persists as it is made), the panel closes and
/// the setup body is deleted.
/datum/preferences/proc/belly_setup_end(reason, datum/vore_preferences/store)
	if(!store)
		store = belly_setup_store()
	if(!belly_setup_body)
		return FALSE
	belly_setup_flush(reason, store)
	var/datum/vore_look/panel = belly_setup_panel()
	if(panel)
		SStgui.close_uis(panel)
	log_vore("[client_ckey]: belly setup body [REF(belly_setup_body)] deleted ([reason])")
	rel_clear(src, nameof(belly_setup_body), OWN_DELETE)
	return TRUE
