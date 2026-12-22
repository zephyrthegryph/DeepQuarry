LIFECYCLE_KEEP_UNLESS_FORCED(/datum/changelog)
/datum/changelog
	var/static/list/changelog_items = list() //: list(text = /datum/asset/changelog_item)
	var/static/list/dates //: list(text)
	var/static/list/testmerges //: list(/datum/tgs_revision_information/test_merge)

CAPABILITIES(/datum/changelog)
	interface("Changelog", state = nameof(GLOB.tgui_always_state))
	ui_shape(dates = list_of(schema_text()))
	op("get_month", ui_act("get_month", arg("date", schema_text(4096))), then(PROC_REF(ui_act_get_month)))

/datum/changelog/ui_prepare(mob/user, datum/tgui/ui)
	if(isnull(dates))
		dates = get_dates()
	if(isnull(testmerges))
		testmerges = get_testmerge_data()

	return TRUE

/datum/changelog/proc/ui_act_get_month(datum/act/op/A, date as text) /*returns: num|list(text|list(text))*/
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	var/datum/asset/changelog_item/changelog_item = changelog_items[date]
	if (!changelog_item)
		changelog_item = new /datum/asset/changelog_item(date)
		changelog_items[date] = changelog_item
	return ui.send_asset(changelog_item)

/datum/changelog/ui_static_data(datum/act/eval/A)
	var/list/data /*: list(text = list(text)) */ = list()
	data["dates"] = dates || get_dates() // dates is filled when the window opens (ui_prepare); a read before that still lists them

	return data

/datum/changelog/proc/get_dates() as /list /*returns: list(text)*/
	. = list()
	var/regex/yml_regex = regex(@"\.yml", "g")
	for(var/archive_file in flist("html/changelogs/archive/"))
		. += replacetext(archive_file, yml_regex, "")

/datum/changelog/proc/get_testmerge_data() as /list /*returns: list(list(text = json))*/
	. = list()
	for(var/datum/tgs_revision_information/test_merge/testmerge in world.TgsTestMerges())
		if(!testmerge.body || findtext(testmerge.title, @"[s]"))
			continue
		var/list/changes = parse_github_changelog(testmerge.body)
		if(!length(changes))
			changes = list("unknown" = list("Changes are not documented. Ask the author ([testmerge.author]) to add a changelog to their PR!"))
		var/list/testmerge_data = list(
			"title" = trimtext("[testmerge.title]"),
			"number" = testmerge.number,
			"author" = testmerge.author,
			"link" = testmerge.url,
			"changes" = changes,
		)
		. += list(testmerge_data)

/proc/parse_github_changelog(body as text) as /list /*returns: list(text = list(text))*/
	// these shouldn't be static, as this will only be called a few times at most in get_testmerge_data, which will only be called once.
	var/regex/cl_pattern = new(@"(:cl:|🆑)([\S \t]*)$")
	var/regex/entry_pattern = new(@"(\w+): (.+)")
	var/regex/end_pattern = new(@"^/(:cl:|🆑)")
	var/regex/newline_pattern = new(@"(\r\n|\r|\n)")

	// no changes, this is just using the default template
	if(findtext_char(body, "add: Added new mechanics or gameplay changes"))
		return

	var/started = FALSE
	var/list/lines /*: list(text) */ = splittext_char(trimtext(body), newline_pattern)

	for(var/line in lines)
		line = trimtext(line)
		if(findtext_char(line, end_pattern))
			break
		if(started)
			if (findtext_char(line, entry_pattern))
				var/change_type = trimtext(entry_pattern.group[1])
				var/change_desc = trimtext(entry_pattern.group[2])
				if(!change_type || !change_desc)
					continue
				LAZYADDASSOCLIST(., change_type, change_desc)
		else
			if(findtext_char(line, cl_pattern))
				started = TRUE
