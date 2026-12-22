#define PLAYER_NOTES_ENTRIES_PER_PAGE 50

/datum/tgui_module/player_notes
	name = "Player Notes"

	var/list/ckeys //: list(text)

	var/current_filter = "" as text
	var/current_page = 1 as num

	var/number_pages = 0 as num

/datum/tgui_module/player_notes/tgui_close(mob/user)
	. = ..()
	if(!QDELETED(src))
		spent(src, user)

/datum/tgui_module/player_notes/proc/filter_ckeys(page as num, filter as text, mob/user) as null
	var/savefile/S=new("data/player_notes.sav")
	var/list/note_keys
	S >> note_keys
	if(!note_keys)
		to_chat(user, "No notes found.")
	else
		note_keys = sortList(note_keys)

		if(filter)
			var/list/results = list()
			var/regex/needle = regex(filter, "i")
			for(var/haystack in note_keys)
				if(needle.Find(haystack))
					results += haystack
			note_keys = results

		// Display the notes on the current page
		set_number_pages(note_keys.len / PLAYER_NOTES_ENTRIES_PER_PAGE)
		// Emulate CEILING(why does BYOND not have ceil, 1)
		if(number_pages != round(number_pages))
			set_number_pages(round(number_pages) + 1)
		var/page_index = page - 1

		if(page_index < 0 || page_index >= number_pages)
			to_chat(user, "No keys found.")
		else
			var/lower_bound = page_index * PLAYER_NOTES_ENTRIES_PER_PAGE + 1
			var/upper_bound = (page_index + 1) * PLAYER_NOTES_ENTRIES_PER_PAGE
			upper_bound = min(upper_bound, note_keys.len)
			set_ckeys(null)
			for(var/index = lower_bound, index <= upper_bound, index++)
				add_ckeys(note_keys[index])

	set_current_filter(filter)

/datum/tgui_module/player_notes/proc/open_legacy(mob/user) as null
	var/datum/admins/A = GLOB.admin_datums[user.ckey]
	A.PlayerNotesLegacy(user)

CAPABILITIES(/datum/tgui_module/player_notes)
	interface("PlayerNotes", rights = R_ADMIN|R_MOD|R_EVENT|R_DEBUG)
	ui_shape(filter = nullable(schema_text()), ckeys = list_of(row(name = schema_text())), pages = int())
	op("show_player_info", ui_act("show_player_info", arg("name", schema_text(4096))), then(PROC_REF(ui_act_show_player_info)))
	op("filter_player_notes", ui_act("filter_player_notes"), asks(/datum/prompt/text, fields = list("title" = "Player notes filter", "question" = "Filter string (case-insensitive regex)", "timeout" = 0)), then(PROC_REF(ui_act_filter_player_notes)))
	op("set_page", ui_act("set_page", arg("index", num())), then(PROC_REF(ui_act_set_page)))
	op("clear_player_info_filter", ui_act("clear_player_info_filter"), then(PROC_REF(ui_act_clear_player_info_filter)))
	op("open_legacy_ui", ui_act("open_legacy_ui"), then(PROC_REF(ui_act_open_legacy_ui)))

/datum/tgui_module/player_notes/proc/ui_act_show_player_info(datum/act/op/A, name as text) as null
	var/mob/user = A.actor
	var/datum/tgui_module/player_notes_info/A2 = new(src)
	A2.set_key(name)
	A2.tgui_interact(user)

/datum/tgui_module/player_notes/proc/ui_act_filter_player_notes(datum/act/op/A) as num
	if(!A.answer)
		return OP_OK
	var/input = text_or_null(A.answer.value)
	set_current_filter(input)
	return OP_OK

/datum/tgui_module/player_notes/proc/ui_act_set_page(datum/act/op/A, index as num) as null
	var/page = index
	set_current_page(page)

/datum/tgui_module/player_notes/proc/ui_act_clear_player_info_filter(datum/act/op/A) as null
	set_current_filter("")

/datum/tgui_module/player_notes/proc/ui_act_open_legacy_ui(datum/act/op/A) as null
	var/mob/user = A.actor
	open_legacy(user)

/datum/tgui_module/player_notes/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()
	data["filter"] = current_filter

	filter_ckeys(current_page, current_filter, user)
	data["ckeys"] = list()
	data["pages"] = number_pages + 1

	for(var/ckey in ckeys)
		data["ckeys"] += list(list(
				"name" = ckey
			))

	return data

// PLAYER NOTES INFO
/datum/tgui_module/player_notes_info
	name = "Player Notes Info"

	var/key = null //: text|null

/datum/tgui_module/player_notes_info/tgui_close(mob/user)
	. = ..()
	if(!QDELETED(src))
		spent(src, user)

CAPABILITIES(/datum/tgui_module/player_notes_info)
	interface("PlayerNotesInfo", rights = R_ADMIN|R_MOD|R_EVENT|R_DEBUG)
	ui_shape(ckey = nullable(schema_text()), age = schema_text(), entries = nullable(list_of(row(comment = schema_text(), author = schema_text(), date = schema_text()))))
	op("cahngekey", ui_act("cahngekey", arg("ckey", schema_text(4096))), then(PROC_REF(ui_act_cahngekey)))
	op("add_player_info", ui_act("add_player_info", arg("ckey", schema_text(4096))), asks(/datum/prompt/text, fields = list("title" = "Add Player Info", "question" = "Write your comment below.", "multiline" = TRUE, "max_len" = MAX_TGUI_INPUT)), then(PROC_REF(ui_act_add_player_info)))
	op("remove_player_info", ui_act("remove_player_info", arg("ckey", schema_text(4096)), arg("index", num())), then(PROC_REF(ui_act_remove_player_info)))

/datum/tgui_module/player_notes_info/proc/ui_act_cahngekey(datum/act/op/A, ckey as text) as num
	set_key(sanitize(ckey))
	return TRUE

/datum/tgui_module/player_notes_info/proc/ui_act_add_player_info(datum/act/op/A, ckey as text) as num
	var/mob/user = A.actor
	var/datum/request/P = A.answer
	var/add = P?.value
	if(!add)
		return FALSE
	notes_add(ckey, add, user)
	return TRUE

/datum/tgui_module/player_notes_info/proc/ui_act_remove_player_info(datum/act/op/A, ckey as text, index_arg as num) as num
	var/mob/user = A.actor
	var/key = ckey
	var/index = index_arg

	notes_del(key, index, user)
	return TRUE

/datum/tgui_module/player_notes_info/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["ckey"] = key
	data["age"] = "unknown"
	data["entries"] = null

	if(!key)
		return data

	var/p_age = "unknown"
	for(var/client/C in GLOB.clients)
		if(C.ckey == key)
			p_age = C.player_age
			break

	data["entries"] = list()

	var/savefile/info = new("data/player_saves/[copytext(key, 1, 2)]/[key]/info.sav")
	var/list/infos
	info >> infos
	if(infos)
		var/update_file = 0
		var/i = 0
		for(var/datum/player_info/I in infos)
			i += 1
			if(!I.timestamp)
				I.set_timestamp("Pre-4/3/2012")
				update_file = 1
			if(!I.rank)
				I.rank = "N/A"
				update_file = 1

			data["entries"] += list(list(
					"comment" = I.content,
					"author" = "[I.author] ([I.rank])",
					"date" = "[I.timestamp]"
				))
		if(update_file) info << infos

	data["age"] = "[p_age]"

	return data

// ==== LEGACY UI ====

/datum/admins/proc/PlayerNotesLegacy(mob/user) as null
	PlayerNotesPageLegacy(1, null, user)

/datum/admins/proc/PlayerNotesFilterLegacy(mob/user) as null
	open_request(src, /datum/prompt/text/player_notes_legacy_filter, PROC_REF(player_notes_filter_entered), answerer = user)

/datum/admins/proc/player_notes_filter_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	PlayerNotesPageLegacy(1, A.answer.value, A.request.answerer)

/datum/prompt/text/player_notes_legacy_filter
	question = "Filter string (case-insensitive regex)"
	title = "Player notes filter"
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/text/player_notes_legacy_filter/normalize(given as text)
	return istext(given) ? given : null

/datum/prompt/text/player_notes_legacy_filter/recheck_extra()
	return QDELETED(owner) || QDELETED(answerer) ? "gone" : null

/datum/admins/proc/PlayerNotesPageLegacy(page as num, filter as text, mob/user) as null
	var/dat = span_bold("Player notes") + " - <a href='byond://?src=[REF(src)];[HrefToken(user)];notes_legacy=filter'>Apply Filter</a><HR>"
	var/savefile/S=new("data/player_notes.sav")
	var/list/note_keys
	S >> note_keys
	if(!note_keys)
		dat += "No notes found."
	else
		dat += "<table>"
		note_keys = sortList(note_keys)

		if(filter)
			var/list/results = list()
			var/regex/needle = regex(filter, "i")
			for(var/haystack in note_keys)
				if(needle.Find(haystack))
					results += haystack
			note_keys = results

		// Display the notes on the current page
		var/number_pages = note_keys.len / PLAYER_NOTES_ENTRIES_PER_PAGE
		// Emulate CEILING(why does BYOND not have ceil, 1)
		if(number_pages != round(number_pages))
			number_pages = round(number_pages) + 1
		var/page_index = page - 1

		if(page_index < 0 || page_index >= number_pages)
			dat += "<tr><td>No keys found.</td></tr>"
		else
			var/lower_bound = page_index * PLAYER_NOTES_ENTRIES_PER_PAGE + 1
			var/upper_bound = (page_index + 1) * PLAYER_NOTES_ENTRIES_PER_PAGE
			upper_bound = min(upper_bound, note_keys.len)
			for(var/index = lower_bound, index <= upper_bound, index++)
				var/t = note_keys[index]
				dat += "<tr><td><a href='byond://?src=[REF(src)];[HrefToken(user)];notes_legacy=show;ckey=[t]'>[t]</a></td></tr>"

		dat += "</table><hr>"

		// Display a footer to select different pages
		for(var/index = 1, index <= number_pages, index++)
			dat += "<a href='byond://?src=[REF(src)];[HrefToken(user)];notes_legacy=list;index=[index];filter=[filter ? url_encode(filter) : 0]'>[index]</a> "
			if(index == page)
				dat = span_bold(dat)

	// structured TGUI AdminReport.
	admin_report_html(user, "Admin Playernotes", dat, src)

/datum/admins/proc/player_has_info_legacy(key as text) as num
	var/savefile/info = new("data/player_saves/[copytext(key, 1, 2)]/[key]/info.sav")
	var/list/infos
	info >> infos
	if(!infos || !infos.len) return 0
	else return 1

/datum/admins/proc/show_player_info_legacy(mob/user, key) as null
	var/dat = ""

	var/p_age = "unknown"
	for(var/client/C in GLOB.clients)
		if(C.ckey == key)
			p_age = C.player_age
			break
	dat += span_black(span_bold("Player age: [p_age]")) + "<br>"

	var/savefile/info = new("data/player_saves/[copytext(key, 1, 2)]/[key]/info.sav")
	var/list/infos
	info >> infos
	if(!infos)
		dat += "No information found on the given key.<br>"
	else
		var/update_file = 0
		var/i = 0
		for(var/datum/player_info/I in infos)
			i += 1
			if(!I.timestamp)
				I.set_timestamp("Pre-4/3/2012")
				update_file = 1
			if(!I.rank)
				I.rank = "N/A"
				update_file = 1
			dat += span_green("[I.content]") + " " + span_italics("by [I.author] ([I.rank])") + " on " + span_italics(span_blue("[I.timestamp]")) + " "
			if(I.author == user.key || I.author == "Adminbot" || ishost(user))
				dat += "<A href='byond://?src=[REF(src)];[HrefToken(user)];remove_player_info_legacy=[key];remove_index=[i]'>Remove</A>"
			dat += "<br><br>"
		if(update_file) info << infos

	dat += "<br>"
	dat += "<A href='byond://?src=[REF(src)];[HrefToken(user)];add_player_info_legacy=[key]'>Add Comment</A><br>"

	// structured TGUI AdminReport.
	admin_report_html(user, "Info on [key]", dat, src)


/datum/admins/proc/topic_add_player_info_legacy(datum/act/op/A, href_add_player_info_legacy as text) as num
	var/mob/user = A.actor
	var/key = href_add_player_info_legacy
	var/add = A.step_value("info")
	if(isnull(add))
		return
	if(!add)
		return
	notes_add(key, add, user)
	show_player_info_legacy(user, key)
	return TRUE

/datum/admins/proc/topic_remove_player_info_legacy(datum/act/op/A, href_remove_player_info_legacy as text, href_remove_index as num) as num
	var/mob/user = A.actor
	var/key = href_remove_player_info_legacy
	notes_del(key, href_remove_index, user)
	show_player_info_legacy(user, key)
	return TRUE

/datum/admins/proc/topic_notes_legacy_show(datum/act/op/A, href_ckey as text, href_mob /*: /mob */) as num
	var/mob/user = A.actor
	var/ckey = href_ckey
	if(!ckey)
		var/mob/M = href_mob
		ckey = M?.ckey
	show_player_info_legacy(user, ckey)
	return TRUE

/datum/admins/proc/topic_notes_legacy_list(datum/act/op/A, href_index as num, href_filter as text) as num
	var/mob/user = A.actor
	var/filter
	if(href_filter && href_filter != "0")
		filter = url_decode(href_filter)
	PlayerNotesPageLegacy(href_index, filter, user)
	return TRUE

/datum/admins/proc/topic_notes_legacy_filter(datum/act/op/A) as num
	var/mob/user = A.actor
	PlayerNotesFilterLegacy(user)
	return TRUE

#undef PLAYER_NOTES_ENTRIES_PER_PAGE
