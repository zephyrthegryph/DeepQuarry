
GLOBAL_LIST_EMPTY(chemical_reaction_logs) //: list(text)

/// `actor` is who mixed it (null: no one did, logged as an EVENT).
/proc/log_chemical_reaction(atom/A, datum/xform/R, multiplier as num, mob/actor) as null
	if(!A || !R)
		return

	var/turf/T = get_turf(A)
	var/logstr = "[actor ? key_name(actor) : "EVENT"] mixed [R.name] ([R.result]) (x[multiplier]) in \the [A] at [T ? "[T.x],[T.y],[T.z]" : "*null*"]"

	var/log_line = "\[[time_stamp()]\] [logstr]"
	LAZYADD(GLOB.chemical_reaction_logs, log_line)

	if(R.important)
		message_admins(logstr)
	log_admin(logstr)

ADMIN_VERB(view_chemical_reaction_logs, R_ADMIN|R_MOD, "Show Chemical Reactions", "Access the chemical reactions log.", ADMIN_CATEGORY_INVESTIGATE)
	var/html = ""
	for(var/entry in GLOB.chemical_reaction_logs)
		html += "[entry]<br>"

	// structured TGUI AdminReport.
	admin_report_html(user, "Chemlogs", html)
