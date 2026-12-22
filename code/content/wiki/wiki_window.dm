// The StationWiki window: one shared window object; each reader's current article is a plain id kept per ckey. The index (every article's
// id, title, path and summary) is static data, sent once per open; ui_data sends only the article the reader is on. Back and forward are
// the page's own history: it asks for an article by id ("open"), and an open from outside (a reference book, a link elsewhere) lands in it.

GLOBAL_DATUM(station_wiki, /datum/station_wiki)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/station_wiki)

/datum/station_wiki
	/// ckey -> the article id that reader is on.
	var/list/article_of //: list(text = text)

CAPABILITIES(/datum/station_wiki)
	interface("StationWiki", title = "Station Wiki", state = nameof(GLOB.tgui_always_state))
	ui_shape(index = any, readmes = any, readme_of = any, empty_folders = any, article = any, requested = any)
	op("open", ui_act("open", arg("id", schema_text(256))), then(PROC_REF(ui_act_open)))

/// Opens the wiki for `user` on article `id` (the home, the root folder's README and listing, when null).
/proc/wiki_open(mob/user, id as text) as null
	if(!user?.client)
		return
	if(!GLOB.station_wiki)
		rel_set(GLOB, nameof(GLOB.station_wiki), new /datum/station_wiki)
	GLOB.station_wiki.show(user, id)

/datum/station_wiki/proc/show(mob/user, id as text) as null
	set_reader_article(user, id)
	tgui_interact(user)
	SStgui.update_user_uis(user, src)

/datum/station_wiki/proc/set_reader_article(mob/user, id as text) as null
	var/key = user?.ckey
	if(!key)
		return
	set_article_of_at(key, "[id]")
	if(GLOB.wiki_trace)
		log_world("WIKI: [key] reads [id]")

/datum/station_wiki/proc/reader_article(mob/user) as text
	return LAZYACCESS(article_of, user?.ckey) || ""

/datum/station_wiki/ui_static_data(datum/act/eval/A)
	return wiki_menu_data()

/// The window's four immutable tables. Build once after the game registries are ready.
/proc/wiki_menu_data() as /list /*returns: list(text = json)*/
	return list("index" = GLOBAL_TABLE_GET(wiki_index_rows_table), "readmes" = GLOBAL_TABLE_GET(wiki_readmes_table), "readme_of" = GLOBAL_TABLE_GET(wiki_readme_of_table), "empty_folders" = GLOBAL_TABLE_GET(wiki_empty_folders_table))

/datum/station_wiki/ui_data(datum/act/eval/A)
	return wiki_window_data(reader_article(A.actor))

/// What the window is sent for a reader on article `id` ("" is the home, which has no article): the one serializer for the window and for the
/// static dump (wiki_dump.dm), so a dumped page is exactly what a reader would be sent.
/proc/wiki_window_data(id as text) as /list /*returns: list(text = list(text = json)|null|text)*/
	if(!id)
		return list("requested" = "", "article" = null)
	var/list/article = wiki_article(id)
	if(!article)
		return list("requested" = id, "article" = null)
	return list("requested" = id, "article" = list(
		"id" = article["id"],
		"title" = article["title"],
		"path" = article["path"],
		"summary" = article["summary"],
		"blocks" = article["blocks"],
		"icon" = article["icon"],
		"icon_state" = article["icon_state"],
		"swatch" = article["swatch"],
	))

/datum/station_wiki/proc/ui_act_open(datum/act/op/A, id as text) as num
	set_reader_article(A.actor, id)
	SStgui.update_user_uis(A.actor, src)
	return OP_OK

/// A client verb, so every player has it from connecting (lobby and observers included), run by name ("station-wiki") from the
/// Status view's quick row and the Menu page's Help section (tgui-panel/statpanel/menu.ts). It carries no category, so the stat panel
/// does not list it a second time in a Help group of its own.
/client/verb/open_station_wiki() as null
	set name = "Station Wiki"
	set hidden = TRUE
	set desc = "Opens the station wiki: every department's reference, guides and lore."
	wiki_open(mob, null)
