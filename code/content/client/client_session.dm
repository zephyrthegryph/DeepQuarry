// One /datum/client_session per connection. It owns the connection-scoped datums (panels,
// the tgui say windows, the tgui window pool, tooltips, media, the loot panel, the
// inspect panel, the keybind editor, the volume panel) and the asset-delivery jobs, so
// client/Destroy is qdel(session) and nothing is missed. /datum/persistent_client stays per
// player; the session is per connection.

// The client's own hrefs (the stat panel, the Discord link, the command bar): ops of its session, so they run as every other link does. Each does
// what the matching /client/proc/topic_* proc says.
CAPABILITIES(/datum/client_session)
	ref_many(nameof(tgui_windows), /datum/tgui_window)
	owns_many(nameof(asset_waiters), /datum/asset_waiter)
	op("priv_msg", topic("priv_msg", arg("priv_msg", schema_text(64), optional = TRUE)), then(PROC_REF(topic_priv_msg)))
	op("mentorhelp_msg", topic("mentorhelp_msg", arg("mentorhelp_msg", schema_text(64), optional = TRUE)), then(PROC_REF(topic_mentorhelp_msg)))
	op("discord_reg", topic("discord_reg", arg("discord_reg", schema_text(128), optional = TRUE)), then(PROC_REF(topic_discord_reg)))
	op("reload_statbrowser", topic("reload_statbrowser"), then(PROC_REF(topic_reload_statbrowser)))
	op("asset_cache_preload_data", topic("asset_cache_preload_data", arg("asset_cache_preload_data", schema_text(), optional = TRUE)), then(PROC_REF(topic_asset_cache_preload_data)))
	op("commandbar_typing", topic("commandbar_typing", arg("verb", schema_text(64), optional = TRUE), arg("argument_length", num(), optional = TRUE)), then(PROC_REF(topic_commandbar_typing)))
	op("open_link", topic("action=openLink", arg("link", schema_text(1024), optional = TRUE)), then(PROC_REF(topic_open_link)))

/datum/client_session/proc/topic_priv_msg(datum/act/op/A, href_priv_msg as text) as null
	client?.topic_priv_msg(A.actor, href_priv_msg)

/datum/client_session/proc/topic_mentorhelp_msg(datum/act/op/A, href_mentorhelp_msg as text) as null
	client?.topic_mentorhelp_msg(A.actor, href_mentorhelp_msg)

/datum/client_session/proc/topic_discord_reg(datum/act/op/A, href_discord_reg as text) as null
	client?.topic_discord_reg(A.actor, href_discord_reg)

/datum/client_session/proc/topic_reload_statbrowser(datum/act/op/A) as null
	client?.topic_reload_statbrowser(A.actor)

/datum/client_session/proc/topic_asset_cache_preload_data(datum/act/op/A, href_asset_cache_preload_data as text) as null
	client?.topic_asset_cache_preload_data(A.actor, href_asset_cache_preload_data)

/datum/client_session/proc/topic_commandbar_typing(datum/act/op/A, href_verb as text, href_argument_length as num) as null
	client?.topic_commandbar_typing(A.actor, href_verb, href_argument_length)

/datum/client_session/proc/topic_open_link(datum/act/op/A, href_link as text) as null
	client?.topic_open_link(A.actor, href_link)

/datum/client_session/New(client/C)
	..()
	client = C

/// Deletes every connection-scoped datum the client holds, then drops the waiters.
/datum/client_session/on_destroy(force as num)
	if(client)
		var/static/list/owned_vars /*: list(text) */ = list("stat_panel", "tgui_panel", "loot_panel", "tooltips", "media", "inspect_panel", "ability_panel", "window_dock", "keybind_editor", "volume_panel", "fakeConversations")
		for(var/var_name in owned_vars)
			var/datum/owned = client.get_var_by_name(var_name)
			if(owned)
				ended_with(owned, src)
			client.set_var_by_name(var_name, null)
		for(var/window_id in tgui_windows)
			var/datum/tgui_window/window = tgui_windows[window_id]
			if(window)
				ended_with(window, src)
	completed_asset_jobs = null
	client = null
	..()

/// Content policy for pooled windows. The browser transport owns only delivery.
/mob/new_player/is_lobby_viewer()
	return TRUE

/datum/client_session/station/window_layout()
	return client?.mob?.read_preference(/datum/preference/choiced/tgui_layout)

/datum/client_session/station/set_window_layout(value as text)
	return client?.prefs?.write_preference(GLOB.preference_entries[/datum/preference/choiced/tgui_layout], value)

/datum/client_session/station/admin_audio_gain()
	return client?.prefs?.read_preference(/datum/preference/numeric/volume/music_gain/admin)
