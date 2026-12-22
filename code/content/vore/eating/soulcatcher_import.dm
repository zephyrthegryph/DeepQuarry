/// Imports soulcatcher settings; `confirm` is the answer to the override warning the import op asks.
/datum/vore_look/proc/import_soulcatcher(mob/host, list/soulcatcher_data /*: list(text = json) */, confirm as text) as num
	if(!host.soulgem)
		return FALSE

	if(!islist(soulcatcher_data))
		tgui_alert_async(host, "The supplied file was not a valid VRDB file.", "Error!")
		return FALSE

	if(LAZYLEN(soulcatcher_data) == 0)
		return FALSE

	if(confirm != "Yes")
		return FALSE

	var/obj/soulgem/gem = host.soulgem

	if(istext(soulcatcher_data["name"]))
		gem.rename(soulcatcher_data["name"])

	if(istext(soulcatcher_data["inside_flavor"]))
		gem.adjust_interior(soulcatcher_data["inside_flavor"])

	if(istext(soulcatcher_data["capture_message"]))
		gem.set_custom_message(soulcatcher_data["capture_message"], SC_CAPTURE_MEESAGE)

	if(istext(soulcatcher_data["transit_message"]))
		gem.set_custom_message(soulcatcher_data["transit_message"], SC_TRANSIT_MESSAGE)

	if(istext(soulcatcher_data["release_message"]))
		gem.set_custom_message(soulcatcher_data["release_message"], SC_RELEASE_MESSAGE)

	if(istext(soulcatcher_data["transfer_message"]))
		gem.set_custom_message(soulcatcher_data["transfer_message"], SC_TRANSFERE_MESSAGE)

	if(istext(soulcatcher_data["delete_message"]))
		gem.set_custom_message(soulcatcher_data["delete_message"], SC_DELETE_MESSAGE)

	if(istext(soulcatcher_data["linked_belly"]))
		gem.apply_stored_belly(soulcatcher_data["linked_belly"])

	if(isnum(soulcatcher_data["setting_flags"]))
		gem.set_setting_flags(NONE)
		gem.toggle_setting(soulcatcher_data["setting_flags"])

	// The host's own panel shows the import unsaved (its Save writes it), not the import window.
	host.vore_panel()?.set_unsaved_changes(TRUE)
	return TRUE
