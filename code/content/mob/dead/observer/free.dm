GLOBAL_LIST_EMPTY(prevent_respawns) //: list(text)

/mob/observer/dead/verb/cleanup() as null
	set name = "Quit This Round"
	set hidden = TRUE // the escape menu's Quit round button runs it by name (client/escape_menu.dm), as it does Ghost
	set desc = "Free your job slot, remove yourself from the manifest, and prevent respawning as this character for this round."

	open_request(src, /datum/prompt/choice, PROC_REF(quit_round_confirmed), answerer = src, title = "Quit This Round", question = "This will free up your job slot, remove you from the manifest, and allow you to respawn as this character. You can rejoin as another character if you like. Do this now?", choices = list("Quit Round", "Cancel"), buttons = TRUE, timeout = 0)

/mob/observer/dead/proc/quit_round_confirmed(datum/act/request/A) as null
	if(A.answer?.value != "Quit Round")
		log_game("quit round: [key_name(src)] chose [A.answer?.value || "nothing"]; nothing changed")
		return

	//Why are you clicking this button?
	if(!mind || !mind.assigned_role)
		log_game("quit round: [key_name(src)] has no job to free (mind [mind ? "present" : "missing"], role [mind?.assigned_role || "none"])")
		to_chat(src,span_warning("Either you haven't played this round, you already used this verb or you left round properly already."))
		return

	log_game("quit round: [key_name(src)] quit the round as [mind.assigned_role]")
	quit_round_release()
