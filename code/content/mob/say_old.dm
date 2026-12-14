// Plain chat line prompts: the speech hotkeys' fallback while the chat page has not loaded (typing_indicator.dm). Procs, not verbs.

/// Asks for a chat line and hands it to `action` (a proc on the mob taking the message).
/// `typing` shows the typing indicator while the window is open.
/mob/proc/ask_chat_line(message, title, action, multiline = FALSE, typing = TRUE)
	PROC_SLOT(action)
	if(typing)
		client?.start_thinking()
		client?.start_typing()
	var/datum/prompt/text/chat_line/line = request_new(src, /datum/prompt/text/chat_line)
	line?.set_action(action)
	request_open(line?.request_set(answerer = src, title = title, question = message, multiline = multiline), PROC_REF(chat_line_entered))

/// An old-style chat line; `action` is the mob proc the line is handed to (a proc-ref slot field: set_action() fills it).
/datum/prompt/text/chat_line
	encode = FALSE
	timeout = 0
	var/action

/datum/prompt/text/chat_line/proc/set_action(action)
	PROC_SLOT(action)
	src.action = action
	tracked_changed(src, nameof(action))

/mob/proc/chat_line_entered(datum/act/request/A)
	if(!A.answer)
		if(A.request.outcome == REQ_CANCELLED && isnull(A.request.value) && !QDELETED(A.request.answerer))
			client?.stop_thinking()
		return
	var/datum/prompt/text/chat_line/prompt = A.answer
	client?.stop_thinking()
	if(A.answer.value)
		PLANNED_CALL(src, prompt.action)(A.answer.value)

/mob/proc/me_verb_subtle_custom_old()

	ask_chat_line("Emote to nearby people, with ability to choose which specific portion of people you wish to target.\nType your message:", "Subtle (Custom)", /mob/verb/me_verb_subtle_custom, TRUE, FALSE)

/mob/proc/psay_old()

	ask_chat_line("Talk to people affected by complete absorbed or dominate predator/prey.\nType your message:", "Psay", /mob/verb/psay, FALSE, FALSE)

/mob/proc/pme_old()

	ask_chat_line("Emote to people affected by complete absorbed or dominate predator/prey.\nType your message:", "Pme", /mob/verb/pme, FALSE, FALSE)

/mob/living/proc/player_narrate_ch()

	ask_chat_line("Narrate an action or event! An alternative to emoting, for when your emote shouldn't start with your name!\nType your message:", "Narrate (Player)", /mob/living/verb/player_narrate, FALSE, FALSE)
