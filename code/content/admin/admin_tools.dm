ADMIN_VERB_ONLY_CONTEXT_MENU(cmd_admin_check_player_logs, R_ADMIN|R_MOD, "Check Mob Logs", mob/living/player in  REGISTRY_MEMBERS(REGISTRY_MOBS))
	user.show_cmd_admin_check_player_logs(STATE_GET(player, mob_misc, logging), player.name, player.ckey, player.mind?.special_role)

//Views specific attack logs belonging to one player.
/client/proc/show_cmd_admin_check_player_logs(list/mob_data, target_name as text, target_ckey /*: /mob/living|text */, target_special as text, is_client as num) as null
	var/datum/player_log_viwer/log_view = new(mob_data, target_name, target_ckey, target_special, is_client)
	log_view.tgui_interact(mob)

ADMIN_VERB(persistent_client_logs, R_ADMIN|R_MOD, "Check Player Logs", "Displays the client logs of the selected ckey.", ADMIN_CATEGORY_LOGS)
	var/mob/answerer = user.mob
	if(QDELETED(answerer))
		return
	open_request(src, /datum/prompt/choice/admin_persistent_logs, PROC_REF(persistent_logs_chosen), answerer = answerer, choices = persistent_clients_by_ckey())

/datum/admin_verb/persistent_client_logs/proc/persistent_logs_chosen(datum/act/request/A) as null
	persistent_logs_answered(A)

/datum/admin_verb/persistent_client_logs/proc/persistent_logs_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/client/user = A.request.answerer?.client
	if(!user)
		return
	var/mob/living/selected_key = A.request.value
	if(!selected_key)
		return

	var/datum/persistent_client/selected = persistent_client_for(selected_key)

	user.show_cmd_admin_check_player_logs(selected.logging, selected.mob()?.name, selected_key, selected.mob()?.mind?.special_role, TRUE)

/datum/prompt/choice/admin_persistent_logs
	question = "Select a ckey to check their logs"
	title = "Ckey"
	rights = R_ADMIN|R_MOD
	timeout = 0
	recheck_on_open = TRUE

/datum/player_log_viwer
	var/list/log_data //: list(text = list(list(text = text|num|null)))
	var/target_name as text|null
	var/target_ckey as text|null
	var/special_role //: text|null
	var/last_refresh = 0 as num
	var/client_view //: num|null

/datum/player_log_viwer/tgui_close(mob/user)
	. = ..()
	set_log_data(null)

/datum/player_log_viwer/New(list/data /*: list(text = list(list(text = text|num|null))) */, name as text, ckey as text, special as text, is_client as num)
	. = ..()
	log_data = data
	target_name = name
	target_ckey = ckey
	special_role = special
	STAMP(src, last_refresh, CLOCK_WORLD)
	client_view = is_client
	if(!islist(log_data))
		log_data = list()
	refresh_data()

CAPABILITIES(/datum/player_log_viwer)
	interface("PlayerLogViewer", rights = R_ADMIN|R_MOD)
	ui_shape(entries = map_of(schema_text(), list_of(row(event_id = num(), time = schema_text(), ckey = nullable(schema_text()), name = schema_text(), loc = nullable(schema_text()), color = nullable(schema_text()), message = schema_text()))), name = nullable(schema_text()), ckey = schema_text(), special = nullable(schema_text()), view_client = bool(), on_cooldown = bool(), all_clients = list_of(schema_text()))
	op("refresh", ui_act("refresh"), then(PROC_REF(ui_act_refresh)))
	op("select_client", ui_act("select_client", arg("ckey")), then(PROC_REF(ui_act_select_client)))

/datum/player_log_viwer/ui_static_data(datum/act/eval/A)
	return list(
		"entries" = log_data,
		"name" = target_name,
		"ckey" = target_ckey,
		"special" = special_role,
		"view_client" = client_view
	)

/// /datum/player_log_viwer's window data.
/datum/player_log_viwer/ui_data(datum/act/eval/A)
	return list(
		"on_cooldown" = refresh_cooldown(),
		"all_clients" = assoc_to_keys(persistent_clients_by_ckey()),
	)

/datum/player_log_viwer/proc/ui_act_refresh(datum/act/op/A) as num
	if(refresh_cooldown())
		return FALSE
	refresh_data()
	STAMP(src, last_refresh, CLOCK_WORLD)
	return TRUE

/datum/player_log_viwer/proc/ui_act_select_client(datum/act/op/A, ckey as text) as num
	if(refresh_cooldown())
		return FALSE
	var/new_ckey = ckey
	if(!(persistent_client_for(new_ckey)))
		return FALSE
	set_target_ckey(new_ckey)
	var/datum/persistent_client/selected = persistent_client_for(new_ckey)
	set_log_data(selected.logging)
	set_target_name(selected.mob()?.name)
	set_special_role(selected.mob()?.mind?.special_role)
	set_client_view(TRUE)
	refresh_data()
	STAMP(src, last_refresh, CLOCK_WORLD)
	return TRUE

/datum/player_log_viwer/proc/refresh_cooldown() as num
	return (ELAPSED(src, last_refresh, CLOCK_WORLD) < 5 SECONDS)

/// Adds the player's logged dialog from the database (io_job: the rows arrive later and the
/// window's static data is resent then).
/datum/player_log_viwer/proc/refresh_data() as null
	if(!CONFIG_GET(flag/database_logging))
		return
	sql_view(src, "dialog", "SELECT mid,time,ckey,mob,area,color,type,message from erro_dialog WHERE ckey = :t_ckey", list("t_ckey" = target_ckey), PROC_REF(sql_rows_arrived))

/datum/player_log_viwer/proc/sql_rows_arrived(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, key as text) as null
	var/list/rows /*: list(list(num|text|list(num)|null)) */ = sql_view_rows(result, error, key, src)
	if(!length(open_tguis)) // closed meanwhile
		return
	if(error)
		for(var/datum/tgui/ui as anything in open_tguis)
			to_chat(ui.user, span_admin("Database query error"))
		return
	if(!islist(log_data))
		set_log_data(list())
	clear_log_data()
	for(var/list/row as anything in rows)
		var/list/timestamped_message = list(
			"event_id" = row[1],
			"time" = row[2],
			"ckey" = row[3],
			"name" = row[4],
			"loc" = row[5],
			"color" = row[6],
			"message" = row[8]
		)
		var/entry_type = row[7]
		if(!islist(log_data[entry_type]))
			set_log_data_at(entry_type, list())
		UNTYPED_LIST_ADD(log_data[entry_type], timestamped_message)
	set_client_view(TRUE)
