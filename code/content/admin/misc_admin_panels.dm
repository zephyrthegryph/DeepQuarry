// Structured TGUI replacements for several read-only / list-style admin panels.
//
// Each panel datum is keyed per-host (or per-user for user-owned reports).
// All clicks act() back to the host's existing Topic handler so the legacy
// dispatch logic stays put — we only restructure the rendering.

// ---- Mind: show_memory (player-facing memory viewer) ----------------------

/datum/mind/proc/open_memory_panel(mob/recipient) as null
	if(!recipient)
		return
	var/datum/mind_memory_panel/panel = new(src, recipient)
	panel.tgui_interact(recipient)

/datum/mind_memory_panel
	var/tmp/datum/mind/source
	var/tmp/mob/recipient

/datum/mind_memory_panel/New(datum/mind/src_mind, mob/recipient_mob)
	..()
	rel_set(src, nameof(source), src_mind)
	rel_set(src, nameof(recipient), recipient_mob)

CAPABILITIES(/datum/mind_memory_panel)
	ref_one(nameof(source))
	ref_one(nameof(recipient))
	interface("MindMemory", title = "Notes", state = nameof(GLOB.tgui_always_state))
	op("add_note", ui_act("add_note"), needs(req(PROC_REF(req_own_memory))), asks(/datum/prompt/text, fields = list("title" = "Add Note", "question" = "Add a note, stored for this round only.", "max_len" = MAX_MESSAGE_LEN, "multiline" = TRUE, "timeout" = 0), step = "note"), then(PROC_REF(ui_act_add_note)))
	ui_shape(name = any, memory = bool(), ambitions = bool(), objectives = list_of())

/datum/mind_memory_panel/ui_prepare(mob/user, datum/tgui/ui)
	if(user != recipient())
		return FALSE
	return TRUE

/// /datum/mind_memory_panel's window data.
/datum/mind_memory_panel/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = text))|text) */ = list()
	if(!source())
		return data
	data["name"] = source().current ? source().current.real_name : (source().name || "(unknown)")
	data["memory"] = source().memory || ""
	data["ambitions"] = source().ambitions || ""
	var/list/objectives /*: list(list(text = text)) */ = list()
	for(var/datum/objective/O in source().objectives)
		objectives += list(list("text" = O.explanation_text))
	data["objectives"] = objectives
	return data

/// Requirement: the notes are the viewer's own.
/datum/mind_memory_panel/proc/req_own_memory(datum/act/op/A) /*returns: path*/
	return (A.actor == recipient() && source()) ? null : MSG(req_silent)

/// Add Note: the answered text joins the round's notes (the memory the antagonist panels also write to).
/datum/mind_memory_panel/proc/ui_act_add_note(datum/act/op/A) as num
	var/note = sanitize(A.step_value("note"))
	if(!note)
		return OP_REFUSED
	source().store_memory(note)
	return OP_OK

/datum/mind/show_memory(mob/recipient)
	open_memory_panel(recipient)

// ---- Tag Menu (admin tagged-datums list) ---------------------------------

/datum/admins/proc/open_tag_menu(mob/user) as null
	if(!user)
		return
	var/datum/tag_menu_panel/panel = new(src)
	panel.tgui_interact(user)

/datum/tag_menu_panel
	var/tmp/datum/admins/holder

/datum/tag_menu_panel/New(datum/admins/owner_holder)
	..()
	rel_set(src, nameof(holder), owner_holder)

CAPABILITIES(/datum/tag_menu_panel)
	ref_one(nameof(holder))
	interface("TagMenu", title = "Tag Menu", rights = R_ADMIN)
	ui_shape(entries = list_of(row(index = int(), ref = num(), name = schema_text(), type = schema_text(), area_coord = schema_text(), health = schema_text(), is_marked = bool())))
	op("refresh", ui_act("refresh"), then(PROC_REF(ui_act_refresh)))
	op("untag", ui_act("untag", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_untag)))
	op("mark", ui_act("mark", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_mark)))
	op("vv", ui_act("vv", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_vv)))
	op("pp", ui_act("pp", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_pp)))
	op("follow", ui_act("follow", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_follow)))

/// /datum/tag_menu_panel's window data.
/datum/tag_menu_panel/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = null|num|text))) */ = list()
	if(!holder())
		return data
	var/list/rows /*: list(list(text = null|num|text)) */ = list()
	var/list/tagged_datums /*: list(/datum) */ = holder().tagged_datums
	var/datum/marked_datum = holder().marked_datum()
	var/index = 0
	for(var/datum/d as anything in tagged_datums)
		index++
		var/area_coord = ""
		var/health_info = ""
		var/atom/atom_d = istype(d, /atom) ? d : null
		if(atom_d)
			area_coord = "[AREACOORD(atom_d)]"
		if(isliving(d))
			var/mob/living/L = d
			health_info = "Vitality: [round(L.vitality() * 100)]%"
		rows += list(list(
			"index" = index,
			"ref" = handle_of(d),
			"name" = "[d]",
			"type" = "[d.type]",
			"area_coord" = area_coord,
			"health" = health_info,
			"is_marked" = (d == marked_datum),
		))
	data["entries"] = rows
	return data

/datum/tag_menu_panel/proc/ui_gate(datum/act/op/A) as num
	if(!holder())
		return FALSE
	return TRUE

/datum/tag_menu_panel/proc/ui_act_refresh(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	return TRUE

/datum/tag_menu_panel/proc/ui_act_untag(datum/act/op/A, ref_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/ref = "[ref_arg]"
	holder().topic_internal(user, list("_src_" = "holder", "del_tag" = ref))
	return TRUE

/datum/tag_menu_panel/proc/ui_act_mark(datum/act/op/A, ref_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/ref = "[ref_arg]"
	holder().topic_internal(user, list("_src_" = "holder", "mark_datum" = ref))
	return TRUE

/datum/tag_menu_panel/proc/ui_act_vv(datum/act/op/A, ref_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/ref = "[ref_arg]"
	user.client?.vv_topic(list("Vars" = ref), TRUE)
	return TRUE

/datum/tag_menu_panel/proc/ui_act_pp(datum/act/op/A, ref_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/ref = "[ref_arg]"
	holder().topic_internal(user, list("_src_" = "holder", "adminplayeropts" = ref))
	return TRUE

/datum/tag_menu_panel/proc/ui_act_follow(datum/act/op/A, ref_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/ref = "[ref_arg]"
	holder().topic_internal(user, list("_src_" = "holder", "adminplayerobservefollow" = ref))
	return TRUE

// ---- ToRban list ---------------------------------------------------------

/datum/torban_panel
	var/list/addresses //: list(text)

/datum/torban_panel/New(list/addr)
	..()
	addresses = addr || list()

CAPABILITIES(/datum/torban_panel)
	interface("TorbanList", title = "Torban", rights = R_ADMIN|R_SERVER)
	ui_shape(addresses = bool())

/// /datum/torban_panel's window data.
/datum/torban_panel/ui_data(datum/act/eval/A)
	return list("addresses" = addresses || list())

// ---- Admin Investigate log viewer ----------------------------------------

/datum/investigate_panel
	var/subject = "" as text
	var/log_text = "" as text

/datum/investigate_panel/New(subj as text, text as text)
	..()
	subject = subj
	log_text = text

CAPABILITIES(/datum/investigate_panel)
	interface("InvestigateLog", rights = R_ADMIN|R_MOD|R_SERVER)
	ui_shape(subject = schema_text(), log_text = schema_text())

/datum/investigate_panel/ui_title(mob/user)
	return "Investigate: [subject]"

/// /datum/investigate_panel's window data.
/datum/investigate_panel/ui_data(datum/act/eval/A)
	return list(
		"subject" = subject,
		"log_text" = log_text,
	)

// ---- NewBan Unban panel --------------------------------------------------

/datum/admins/proc/open_unban_panel(mob/user) as null
	if(!user)
		return
	var/datum/unban_panel/panel = new(src)
	panel.tgui_interact(user)

/datum/unban_panel
	var/tmp/datum/admins/holder
	var/list/shown_rows //: list(list(text = text))


/datum/unban_panel/New(datum/admins/owner_holder)
	..()
	rel_set(src, nameof(holder), owner_holder)

CAPABILITIES(/datum/unban_panel)
	ref_one(nameof(holder))
	interface("UnbanPanel", title = "Unban", rights = R_ADMIN)
	ui_shape(bans = list_of(row(key_id = schema_text(), key = schema_text(), id = schema_text(), ip = schema_text(), reason = schema_text(), by = schema_text(), expiry = schema_text())), count = int())
	op("refresh", ui_act("refresh"), then(PROC_REF(ui_act_refresh)))
	op("unban", ui_act("unban", arg("key_id", schema_text(4096))), then(PROC_REF(ui_act_unban)))
	op("edit", ui_act("edit", arg("key_id", schema_text(4096))), then(PROC_REF(ui_act_edit)))

/datum/unban_panel/ui_opening(mob/user, datum/tgui/ui)
	snapshot_bans()

/datum/unban_panel/proc/snapshot_bans() as null
	var/list/rows /*: list(list(text = text)) */ = list()
	if(!GLOB.banlist)
		set_shown_rows(rows)
		return
	// GLOB.banlist is a shared savefile cursor — record the prior cd
	// and restore it after the snapshot so concurrent ban operations
	// don't see a drifted current-directory.
	var/prior_cd = GLOB.banlist.cd
	GLOB.banlist.cd = "/base"
	for(var/A in GLOB.banlist.dir)
		GLOB.banlist.cd = "/base/[A]"
		var/key = GLOB.banlist["key"]
		var/id = GLOB.banlist["id"]
		var/ip = GLOB.banlist["ip"]
		var/reason = GLOB.banlist["reason"]
		var/by = GLOB.banlist["bannedby"]
		var/expiry
		if(GLOB.banlist["temp"])
			var/raw_min = GLOB.banlist["minutes"]
			if(raw_min >= 1440)
				expiry = "[round(raw_min / 1440, 0.1)] Days"
			else if(raw_min >= 60)
				expiry = "[round(raw_min / 60, 0.1)] Hours"
			else
				expiry = "[raw_min] Minutes"
		else
			expiry = "Permaban"
		rows += list(list(
			"key_id" = "[key][id]",
			"key" = "[key]",
			"id" = "[id]",
			"ip" = "[ip]",
			"reason" = "[reason]",
			"by" = "[by]",
			"expiry" = "[expiry]",
		))
	GLOB.banlist.cd = prior_cd
	set_shown_rows(rows)

/// /datum/unban_panel's window data.
/datum/unban_panel/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = text))|num) */ = list()
	if(!holder())
		return data
	data["bans"] = shown_rows || list()
	data["count"] = length(shown_rows)
	return data

/datum/unban_panel/proc/ui_gate(datum/act/op/A) as num
	if(!holder())
		return FALSE
	return TRUE

/datum/unban_panel/proc/ui_act_refresh(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	snapshot_bans()
	return TRUE

/datum/unban_panel/proc/ui_act_unban(datum/act/op/A, key_id_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/key_id = "[key_id_arg]"
	holder().topic_internal(user, list("unbanf" = key_id))
	snapshot_bans()
	return TRUE

/datum/unban_panel/proc/ui_act_edit(datum/act/op/A, key_id_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/key_id = "[key_id_arg]"
	holder().topic_internal(user, list("unbane" = key_id))
	snapshot_bans()
	return TRUE

// (newbanjob unjobbanpanel was dead code — file not in DME; no panel here.)

// ---- Job-Ban Panel (admin) ----------------------------------------------

/// Open panels: "holder-target" key -> the panel's handle (a panel deleted elsewhere stops resolving).
GLOBAL_LIST_EMPTY(jobban_panels) //: list(text = null|num|text)

/datum/admins/proc/open_jobban_panel(mob/target) as null
	if(!owner()?.mob || !target)
		return
	var/key = "[handle_text(handle_of(src))]-[handle_text(handle_of(target))]"
	var/datum/jobban_panel/panel = handle_get(LAZYACCESS(GLOB.jobban_panels, key))
	if(!panel)
		panel = new(src, target)
		GLOB.jobban_panels[key] = handle_of(panel)
	panel.tgui_interact(owner().mob)

/datum/jobban_panel
	var/tmp/datum/admins/holder
	var/tmp/mob/target

/datum/jobban_panel/New(datum/admins/owner_holder, mob/target_mob)
	..()
	rel_set(src, nameof(holder), owner_holder)
	rel_set(src, nameof(target), target_mob)

// leaves the per-admin panel index.
/datum/jobban_panel/lifecycle_dematerialize()
	..()
	if(holder() && target())
		var/panel_key_id = "[handle_text(handle_of(holder()))]-[handle_text(handle_of(target()))]"
		if(GLOB.jobban_panels)
			GLOB.jobban_panels -= panel_key_id

CAPABILITIES(/datum/jobban_panel)
	ref_one(nameof(holder))
	ref_one(nameof(target))
	interface("JobBanPanel", rights = R_ADMIN|R_MOD)
	ui_shape(target_name = schema_text(), target_ref = num(), departments = list_of(row(title = schema_text(), color = schema_text(), dept_bantype = nullable(schema_text()), is_dept_banned = bool(), jobs = list_of(row(title = schema_text(), display = nullable(schema_text()), is_banned = bool())))))
	op("toggle_job", ui_act("toggle_job", arg("title", schema_text(4096))), then(PROC_REF(ui_act_toggle_job)))
	op("toggle_dept", ui_act("toggle_dept", arg("bantype", schema_text(4096))), then(PROC_REF(ui_act_toggle_dept)))
	op("refresh", ui_act("refresh"), then(PROC_REF(ui_act_refresh)))

/datum/jobban_panel/ui_prepare(mob/user, datum/tgui/ui)
	if(!holder() || !target())
		return FALSE
	return TRUE

/datum/jobban_panel/ui_title(mob/user)
	return "Job-Ban Panel: [target().name]"

/proc/build_jobban_offmap_job_titles() as /list /*returns: list(text)*/
	var/list/titles /*: list(text) */ = list()
	for(var/dept in GLOB.offmap_departments)
		for(var/jobPos in SSjob.get_job_titles_in_department(dept))
			if(!jobPos)
				continue
			var/datum/job/job = SSjob.get_job(jobPos)
			if(!job)
				continue
			titles += job.title
	return titles

GLOBAL_TABLE(jobban_offmap_job_titles, GLOBAL_PROC_REF(build_jobban_offmap_job_titles)) //: list(text = list(text))

GLOBAL_LIST_INIT(jobban_dept_layout, list( //: list(list(text = null|text))
	list("title" = "Command Positions",     "color" = "#ccccff", "dept_bantype" = "commanddept",     "dept_const" = DEPARTMENT_COMMAND,     "extra_jobs" = null),
	list("title" = "Security Positions",    "color" = "#ffddf0", "dept_bantype" = "securitydept",    "dept_const" = DEPARTMENT_SECURITY,    "extra_jobs" = null),
	list("title" = "Engineering Positions", "color" = "#fff5cc", "dept_bantype" = "engineeringdept", "dept_const" = DEPARTMENT_ENGINEERING, "extra_jobs" = null),
	list("title" = "Cargo Positions",       "color" = "#fff5cc", "dept_bantype" = "cargodept",       "dept_const" = DEPARTMENT_CARGO,       "extra_jobs" = null),
	list("title" = "Medical Positions",     "color" = "#ffeef0", "dept_bantype" = "medicaldept",     "dept_const" = DEPARTMENT_MEDICAL,     "extra_jobs" = null),
	list("title" = "Science Positions",     "color" = "#e79fff", "dept_bantype" = "sciencedept",     "dept_const" = DEPARTMENT_RESEARCH,    "extra_jobs" = null),
	list("title" = "Exploration Positions", "color" = "#ebb8fc", "dept_bantype" = "explorationdept", "dept_const" = DEPARTMENT_PLANET,      "extra_jobs" = null),
))

/datum/jobban_panel/proc/get_dept_job_titles(dept_const as text) as /list /*returns: list(text)*/
	var/static/list/titles_by_dept /*: list(text = list(text)) */
	if(!titles_by_dept)
		titles_by_dept = list()
	var/key = "[dept_const]"
	if(!titles_by_dept[key])
		var/list/cached /*: list(text) */ = list()
		for(var/jobPos in SSjob.get_job_titles_in_department(dept_const))
			if(!jobPos)
				continue
			var/datum/job/job = SSjob.get_job(jobPos)
			if(!job)
				continue
			cached += job.title
		titles_by_dept[key] = cached
	return titles_by_dept[key]

/datum/jobban_panel/proc/build_dept_block(dept_const as text, dept_title as text, dept_bantype as text, color as text) as /list /*returns: list(text = list(list(text = null|num|text))|num|text)*/
	var/list/jobs /*: list(list(text = null|num|text)) */ = list()
	for(var/title in get_dept_job_titles(dept_const))
		jobs += list(list(
			"title" = title,
			"display" = null,
			"is_banned" = !!jobban_isbanned(target(), title),
		))
	return list(
		"title" = dept_title,
		"color" = color,
		"dept_bantype" = dept_bantype,
		"is_dept_banned" = dept_bantype ? !!jobban_isbanned(target(), dept_bantype) : FALSE,
		"jobs" = jobs,
	)

/// /datum/jobban_panel's window data.
/datum/jobban_panel/ui_data(datum/act/eval/A)
	var/list/data = list()
	if(!target())
		return data
	data["target_name"] = target().name
	data["target_ref"] = handle_of(target())
	var/list/departments = list()
	for(var/list/layout_entry /*: list(text = null|text) */ in GLOB.jobban_dept_layout)
		departments += list(build_dept_block(layout_entry["dept_const"], layout_entry["title"], layout_entry["dept_bantype"], layout_entry["color"]))

	// Offmap is the union of multiple departments.
	var/list/offmap_block_jobs /*: list(list(text = null|num|text)) */ = list()
	for(var/title in GLOBAL_TABLE_GET(jobban_offmap_job_titles))
		offmap_block_jobs += list(list(
			"title" = title,
			"display" = null,
			"is_banned" = !!jobban_isbanned(target(), title),
		))
	departments += list(list(
		"title" = "Offmap Positions",
		"color" = "#00ffff",
		"dept_bantype" = "offmapdept",
		"is_dept_banned" = !!jobban_isbanned(target(), "offmapdept"),
		"jobs" = offmap_block_jobs,
	))

	// Civilian block; the upstream panel also appended Internal Affairs Agent here.
	var/list/civilian = build_dept_block(DEPARTMENT_CIVILIAN, "Civilian Positions", "civiliandept", "#dddddd")
	var/list/civ_jobs = civilian["jobs"]
	civ_jobs += list(list(
		"title" = JOB_INTERNAL_AFFAIRS_AGENT,
		"display" = null,
		"is_banned" = !!jobban_isbanned(target(), JOB_INTERNAL_AFFAIRS_AGENT),
	))
	civilian["jobs"] = civ_jobs
	departments += list(civilian)
	departments += list(build_dept_block(DEPARTMENT_SYNTHETIC, "Synthetic Positions", "nonhumandept", "#ccffcc"))

	// Antagonist block — driven by the antag service, not by SSjob department.
	var/list/antag_jobs /*: list(list(text = num|text)) */ = list()
	var/dept_antag_ban = !!jobban_isbanned(target(), JOB_SYNDICATE)
	for(var/antag_type in antag_all_antag_types())
		var/datum/antagonist/antag = antag_all_antag_types()[antag_type]
		if(!antag || !antag.bantype)
			continue
		antag_jobs += list(list(
			"title" = "[antag.bantype]",
			"display" = "[antag.role_text]",
			"is_banned" = !!jobban_isbanned(target(), "[antag.bantype]") || dept_antag_ban,
		))
	departments += list(list(
		"title" = "Antagonist Positions",
		"color" = "#ffeeaa",
		"dept_bantype" = "Syndicate",
		"is_dept_banned" = dept_antag_ban,
		"jobs" = antag_jobs,
	))

	// Misc roles.
	var/static/list/misc_roles /*: list(text) */ = list(JOB_DIONAEA, JOB_GRAFFITI, JOB_CUSTOM_LOADOUT, JOB_PAI, JOB_GHOSTROLES, JOB_ANTAGHUD)
	var/list/misc_jobs /*: list(list(text = null|num|text)) */ = list()
	for(var/entry in misc_roles)
		misc_jobs += list(list(
			"title" = entry,
			"display" = null,
			"is_banned" = !!jobban_isbanned(target(), entry),
		))
	departments += list(list(
		"title" = "Other Roles",
		"color" = "#ccccff",
		"dept_bantype" = null,
		"is_dept_banned" = FALSE,
		"jobs" = misc_jobs,
	))

	data["departments"] = departments
	return data

/datum/jobban_panel/proc/ui_gate(datum/act/op/A) as num
	if(!holder() || !target())
		return FALSE
	return TRUE

/datum/jobban_panel/proc/ui_act_toggle_job(datum/act/op/A, title_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/title = "[title_arg]"
	holder().topic_internal(user, list("_src_" = "holder", "jobban3" = title, "jobban4" = handle_of(target())))
	return TRUE

/datum/jobban_panel/proc/ui_act_toggle_dept(datum/act/op/A, bantype_arg as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/bantype = "[bantype_arg]"
	holder().topic_internal(user, list("_src_" = "holder", "jobban3" = bantype, "jobban4" = handle_of(target())))
	return TRUE

/datum/jobban_panel/proc/ui_act_refresh(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	return TRUE

// ---- Vending log viewer --------------------------------------------------

/datum/vending_log_panel
	var/machine_name = "" as text
	var/user_name = "" as text
	var/list/entries //: list(list(null|text))

/datum/vending_log_panel/New(mach_name as text, viewer_name as text, list/log_entries)
	..()
	machine_name = mach_name
	user_name = viewer_name
	entries = log_entries || list()

CAPABILITIES(/datum/vending_log_panel)
	interface("VendingLog", state = nameof(GLOB.tgui_default_state))
	ui_shape(machine_name = schema_text(), user_name = schema_text(), entries = list_of())

/datum/vending_log_panel/ui_title(mob/user)
	return "[machine_name] Vending Log"

/// /datum/vending_log_panel's window data.
/datum/vending_log_panel/ui_data(datum/act/eval/A)
	return list(
		"machine_name" = machine_name,
		"user_name" = user_name,
		"entries" = entries,
	)

// ZAS Variable Settings panel (/datum/vs_control + VsSettings.tsx) was the
// admin UI for the ZAS atmos engine's tunable knobs. The atmos engine moved
// from ZAS to LINDA, those knobs no longer exist, and the panel's data
// source (settings, plc.settings, plc.vars) is gone. Block removed.

// ---- admin_verbs Delete Book (library admin) -----------------------------

/datum/delete_book_panel
	var/tmp/obj/machinery/librarycomp/our_comp
	var/list/books //: list(/obj/item/book)
	var/error_msg = "" as text


/datum/delete_book_panel/New(obj/machinery/librarycomp/comp, list/book_rows, error as text)
	..()
	rel_set(src, nameof(our_comp), comp)
	set_books(book_rows || list())
	set_error_msg(error || "")

CAPABILITIES(/datum/delete_book_panel)
	ref_one(nameof(our_comp))
	interface("DeleteBookPanel", title = "Delete Book", rights = R_ADMIN)
	ui_shape(books = list_of(row(id = schema_text(), author = schema_text(), title = schema_text(), category = schema_text())), error = schema_text(), sort_by = schema_text())
	op("sort", ui_act("sort", arg("by", schema_text(4096))), then(PROC_REF(ui_act_sort)))
	op("order_by_id", ui_act("order_by_id"), then(PROC_REF(ui_act_order_by_id)))
	op("delete", ui_act("delete", arg("id", schema_text(4096))), then(PROC_REF(ui_act_delete)))

/// /datum/delete_book_panel's window data.
/datum/delete_book_panel/ui_data(datum/act/eval/A)
	return list(
		"books" = books,
		"error" = error_msg,
		"sort_by" = our_comp() ? our_comp().sortby : "",
	)

/datum/delete_book_panel/proc/ui_gate(datum/act/op/A) as num
	if(!our_comp())
		return FALSE
	return TRUE

/datum/delete_book_panel/proc/ui_act_sort(datum/act/op/A, by_arg as text) as num
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	if(!ui_gate(A))
		return FALSE
	var/by = "[by_arg]"
	our_comp().tgui_act("sort", list("field" = by), ui, ui.state())
	return TRUE

/datum/delete_book_panel/proc/ui_act_order_by_id(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	if(!ui_gate(A))
		return FALSE
	our_comp().tgui_act("orderbyid", list(), ui, ui.state())
	return TRUE

/datum/delete_book_panel/proc/ui_act_delete(datum/act/op/A, id_arg as text) as num
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	if(!ui_gate(A))
		return FALSE
	var/id = "[id_arg]"
	our_comp().tgui_act("delid", list("id" = id), ui, ui.state())
	return TRUE

// ---- Syndicate beacon (Virgo) --------------------------------------------

CAPABILITIES(/obj/machinery/syndicate_beacon/virgo)
	interface("SyndicateBeacon", title = "Ominous Beacon", state = nameof(GLOB.tgui_default_state))
	ui_shape(temp = schema_text(), selfdestructing = bool(), charges = int(), recognized = bool(), connection_severed = bool(), user_ref = nullable(num()), user_name = schema_text(), honorific = schema_text())
	without("ui_open")
	op("transfer_supplies", ui_act("transfer_supplies", arg("mob_ref", schema_ref(/mob))), then(PROC_REF(ui_act_transfer_supplies)))
	op("use", hand(), priority(OP_PRIORITY_DEFAULT), ungated(), label("Use"), then(PROC_REF(interaction_use)))

/obj/machinery/syndicate_beacon/virgo/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["charges"] = charges
	var/list/merged_1 /*: list(text = null|num|text) */ = ui_data_obj_machinery_syndicate_beacon_virgo(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/syndicate_beacon/virgo's window data.
/obj/machinery/syndicate_beacon/virgo/proc/ui_data_obj_machinery_syndicate_beacon_virgo(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = null|num|text)*/
	var/list/data /*: list(text = null|num|text) */ = list()
	data["temp"] = temptext || ""
	data["selfdestructing"] = !!selfdestructing
	if(ui_viewer_fact(user, "person_console"))
		data["recognized"] = !!is_special_character(user)
		data["connection_severed"] = (charges < 1) && !is_special_character(user)
		data["user_ref"] = handle_of(user)
		data["user_name"] = user.name
		var/honorific = "Mr."
		if(user.gender == FEMALE)
			honorific = "Ms."
		data["honorific"] = honorific
	else
		data["recognized"] = FALSE
		data["connection_severed"] = TRUE
		data["user_ref"] = null
		data["user_name"] = ""
		data["honorific"] = ""
	return data

/obj/machinery/syndicate_beacon/virgo/proc/ui_act_transfer_supplies(datum/act/op/A, mob_ref /*: /mob */) as num
	var/mob/user = A.actor
	if(!isnull(mob_ref) && !(mob_ref in ui_source_registry_members_registry_mobs()))
		return FALSE
	if(isnull(mob_ref))
		return FALSE
	var/mob/M = mob_ref
	betraitor(user, M)
	return TRUE

/// The list the UI_ARG_REF rows resolve refs in.
/obj/machinery/syndicate_beacon/virgo/proc/ui_source_registry_members_registry_mobs() as /list /*returns: list(/datum)*/
	return REGISTRY_MEMBERS(REGISTRY_MOBS)

/obj/machinery/syndicate_beacon/virgo/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	user.set_machine(src)
	tgui_interact(user)
	return TRUE

/// The source this refers to (a relation view: null once that is deleted).
/datum/mind_memory_panel/proc/source() as /datum/mind
	return source

/// The recipient this refers to (a relation view: null once that is deleted).
/datum/mind_memory_panel/proc/recipient() as /mob
	return recipient

/// The our_comp this refers to (a relation view: null once that is deleted).
/datum/delete_book_panel/proc/our_comp() as /obj/machinery/librarycomp
	return our_comp

/// The holder this refers to (a relation view: null once that is deleted).
/datum/tag_menu_panel/proc/holder() as /datum/admins
	return holder

/// The holder this refers to (a relation view: null once that is deleted).
/datum/unban_panel/proc/holder() as /datum/admins
	return holder

/// The holder this refers to (a relation view: null once that is deleted).
/datum/jobban_panel/proc/holder() as /datum/admins
	return holder

/// The target this refers to (a relation view: null once that is deleted).
/datum/jobban_panel/proc/target() as /mob
	return target
