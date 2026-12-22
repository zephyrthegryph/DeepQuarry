/////////////////////////////////////////
//			Alt Title Code
/////////////////////////////////////////

/datum/alt_title
	var/title = "GENERIC ALT TITLE" as text				// What the Alt-Title is called
	var/title_blurb = null as text|null						// What's amended to the job description for this Job title. If nothing's added, leave null.
	var/title_outfit = null /* The outfit used by the alt-title. If it's the same as the base job, leave this null. */ //: path|null
	var/list/mail_goodies = null //: list(path|text = num)
	var/exclusive_mail_goodies = FALSE as num
