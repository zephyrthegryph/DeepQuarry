// Latest News (station newspaper for new players) — structured TGUI.
// Image attachments (browse_rsc) are dropped in this view; the legacy panel
// served them inline but TGUI assets aren't wired for per-news-page images.

/mob/new_player
	var/datum/news_panel/news_panel_cache

CAPABILITIES(/mob/new_player)
	owns_one(nameof(join_body), /mob/living/carbon/human)
	owns_one(nameof(news_panel_cache), /datum/news_panel)
	owns_one(nameof(late_choices_dialog), /datum/tgui_module/late_choices)
	owns_one(nameof(lobby_window), /datum/tgui_window)
	owns_one(nameof(manifest_dialog), /datum/tgui_module/crew_manifest/new_player)
	owns_one(nameof(poll_browser_dialog), /datum/poll_browser_dialog)
	owns_one(nameof(privacy_poll_dialog), /datum/privacy_poll_dialog)
	interface("LobbyMenu", state = nameof(GLOB.tgui_always_state), pinned = TRUE, preinitialized = TRUE)
	ui_shape(ready = bool(), server_name = schema_text(), map = schema_text(), station_time = schema_text(), display_loading = bool(), round_start = bool(), round_playing = bool(), round_time = schema_text(), new_news = bool(), can_submit_feedback = bool(), show_station_news = bool(), new_station_news = bool(), new_changelog = bool(), can_start_now = bool(), immediate_start = bool())
	without("ui_open")
	op("character_setup", ui_act("character_setup"), then(PROC_REF(ui_act_character_setup)))
	op("game_options", ui_act("game_options"), then(PROC_REF(ui_act_game_options)))
	op("wiki", ui_act("wiki"), then(PROC_REF(ui_act_wiki)))
	op("ready", ui_act("ready"), then(PROC_REF(ui_act_ready)))
	op("manifest", ui_act("manifest"), then(PROC_REF(ui_act_manifest)))
	op("late_join", ui_act("late_join"), then(PROC_REF(ui_act_late_join)))
	op("observe", ui_act("observe"), asks(/datum/prompt/choice/lobby_observe, fields = list("title" = "Observe Round?", "question" = "Are you sure you wish to observe? If you do, make sure to not use any knowledge gained from observing if you decide to join later."), step = "observe", when_proc = PROC_REF(round_observable)), then(PROC_REF(ui_act_observe)))
	op("give_feedback", ui_act("give_feedback"), then(PROC_REF(ui_act_give_feedback)))
	op("open_station_news", ui_act("open_station_news"), then(PROC_REF(ui_act_open_station_news)))
	op("open_changelog", ui_act("open_changelog"), then(PROC_REF(ui_act_open_changelog)))
	op("keyboard", ui_act("keyboard"), then(PROC_REF(ui_act_keyboard)))
	op("start_immediately", ui_act("start_immediately"), then(PROC_REF(ui_act_start_immediately)))

/datum/news_panel
	var/mob/new_player/host
	var/datum/feed_channel/channel

/datum/news_panel/New(mob/new_player/host_mob, datum/feed_channel/CHANNEL)
	rel_set(src, nameof(host), host_mob)
	rel_set(src, nameof(channel), CHANNEL)

CAPABILITIES(/datum/news_panel)
	ref_one(nameof(host), /mob/new_player)
	ref_one(nameof(channel), /datum/feed_channel)
	interface("LatestNews", title = "Latest News", state = nameof(GLOB.tgui_always_state))
	ui_shape(channel_name = schema_text(), page = int(), total = int(), has_messages = bool(), title = schema_text(), author = schema_text(), body = schema_text())
	op("next", ui_act("next"), then(PROC_REF(ui_act_next)))
	op("prev", ui_act("prev"), then(PROC_REF(ui_act_prev)))

/datum/news_panel/ui_prepare(mob/user, datum/tgui/ui)
	if(!host || user != host)
		return FALSE
	return TRUE

/// /datum/news_panel's window data.
/datum/news_panel/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = num|text) */ = list()
	data["channel_name"] = ""
	data["page"] = 0
	data["total"] = 0
	data["has_messages"] = FALSE
	data["title"] = ""
	data["author"] = ""
	data["body"] = ""
	if(!host || !channel)
		return data
	data["channel_name"] = channel.channel_name
	data["page"] = host.current_news_page || 0
	data["total"] = length(channel.messages)
	data["has_messages"] = length(channel.messages) > 0
	if(host.current_news_page && length(channel.messages))
		var/datum/feed_message/M = channel.messages[host.current_news_page]
		data["title"] = "[M.title]"
		data["author"] = "[M.author]"
		data["body"] = "[M.body]"
	return data

/datum/news_panel/proc/ui_gate(datum/act/op/A) as num
	if(!host || !channel)
		return FALSE
	return TRUE

/datum/news_panel/proc/ui_act_next(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!host.current_news_page || !channel.messages || host.current_news_page == channel.messages.len)
		return TRUE
	host.set_current_news_page(host.current_news_page + 1)
	play_sfx(host.loc, SFX_PAGETURN)
	return TRUE

/datum/news_panel/proc/ui_act_prev(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!host.current_news_page || !channel.messages || host.current_news_page <= 1)
		return TRUE
	host.set_current_news_page(host.current_news_page - 1)
	play_sfx(host.loc, SFX_PAGETURN)
	return TRUE

/mob/new_player/proc/show_latest_news(datum/feed_channel/CHANNEL) as null
	if(!GLOB.news_data || !GLOB.news_data.station_newspaper())
		return
	if(!news_panel_cache)
		rel_set(src, nameof(news_panel_cache), new /datum/news_panel(src, CHANNEL))
	else
		rel_set(news_panel_cache, nameof(news_panel_cache.channel), CHANNEL)
	if(!current_news_page && length(CHANNEL.messages))
		set_current_news_page(1)
	news_panel_cache.tgui_interact(src)
	client.seen_news = 1

