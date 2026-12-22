LIFECYCLE_KEEP_UNLESS_FORCED(/datum/getrev)
/datum/getrev
	var/commit  /* git rev-parse HEAD */ //: text|null
	var/date //: text|num|null
	var/originmastercommit  /* git rev-parse origin/master */ //: text|null
	var/list/testmerge //: list(/datum/tgs_revision_information/test_merge)

/datum/getrev/New()
	// Staged stations run outside the checkout.
	if(fexists("data/revision.txt"))
		commit = trim(file2text("data/revision.txt"))
		if(length(commit) == 40)
			return
	commit = rustg_git_revparse("HEAD")
	if(length(commit) != 40)
		commit = null
		return
	date = rustg_git_commit_date(commit)
	originmastercommit = rustg_git_revparse("origin/master")
	if(length(originmastercommit) != 40)
		originmastercommit = null

/datum/getrev/proc/load_tgs_info() as null
	testmerge = world.TgsTestMerges()
	var/datum/tgs_revision_information/revinfo = world.TgsRevision()
	if(revinfo)
		commit = revinfo.commit
		originmastercommit = revinfo.origin_commit
		date = revinfo.timestamp || rustg_git_commit_date(commit)

	// goes to DD log and config_error.txt
	log_world(get_log_message())

/datum/getrev/proc/get_log_message() as text
	var/list/msg /*: list(text) */ = list()
	msg += "Running VOREStation revision: [date]"
	if(originmastercommit)
		msg += "origin/master: [originmastercommit]"

	for(var/line in testmerge)
		var/datum/tgs_revision_information/test_merge/tm = line
		msg += "Test merge active of PR #[tm.number] commit [tm.head_commit]"

	if(commit && commit != originmastercommit)
		msg += "HEAD: [commit]"
	else if(!originmastercommit)
		msg += "No commit information"

	msg += "Running rust-g version [rustg_get_version()]"

	return msg.Join("\n")

/datum/getrev/proc/GetTestMergeInfo(header = TRUE as num) as text
	if(!length(testmerge))
		return ""
	. = header ? "The following pull requests are currently test merged:<br>" : ""
	for(var/line in testmerge)
		var/datum/tgs_revision_information/test_merge/tm = line
		var/cm = tm.head_commit
		var/details = ": '" + html_encode(tm.title) + "' by " + html_encode(tm.author) + " at commit " + html_encode(copytext_char(cm, 1, 11))
		. += "<a href=\"[CONFIG_GET(string/githuburl)]/pull/[tm.number]\">#[tm.number][details]</a><br>"

/client/verb/showrevinfo() as null
	set hidden = TRUE // the Menu page
	set name = "Show Server Revision"
	set desc = "Check the current server code revision"

	var/list/msg /*: list(null|text) */ = list()
	// Round ID
	if(GLOB.round_id)
		msg += span_bold("Round ID") + ": [GLOB.round_id]"

	msg += span_bold("BYOND Version") + ": [world.byond_version].[world.byond_build]"
	if(DM_VERSION != world.byond_version || DM_BUILD != world.byond_build)
		msg += span_bold("Compiled with BYOND Version") + ": [DM_VERSION].[DM_BUILD]"

	// Revision information
	var/datum/getrev/revdata = GLOB.revdata
	if(revdata.date)
		msg += span_bold("Server revision compiled on") + ": [revdata.date]"
	var/pc = revdata.originmastercommit
	if(pc)
		msg += span_bold("Master commit") + ": <a href=\"[CONFIG_GET(string/githuburl)]/commit/[pc]\">[pc]</a>"
	if(length(revdata.testmerge))
		msg += revdata.GetTestMergeInfo()
	if(revdata.commit && revdata.commit != revdata.originmastercommit)
		msg += span_bold("Local commit") + ": [revdata.commit]"
	else if(!pc)
		msg += "No commit information"
	if(world.TgsAvailable())
		var/datum/tgs_version/version = world.TgsVersion()
		msg += span_bold("TGS version") + ": [version.raw_parameter]"
		msg += span_bold("DMAPI version") + ": [TGS_DMAPI_VERSION]"

	to_chat(src, fieldset_block("Server Revision Info", span_infoplain(jointext(msg, "<br>")), "boxed_message"), type = MESSAGE_TYPE_INFO)
