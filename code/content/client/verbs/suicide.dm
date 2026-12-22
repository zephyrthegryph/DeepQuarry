
/mob/living/carbon/human/verb/suicide() as null /// At best, useful for admins to see if it's being called.
	set hidden = 1

	if (stat == DEAD)
		to_chat(src, "You're already dead!")
		return

	if (!SSticker)
		to_chat(src, "You can't commit suicide before the game starts!")
		return

	to_chat(src, span_warning("No. Adminhelp if there is a legitimate reason, and please review our server rules."))
	message_admins("[ckey] has tried to trigger the suicide verb as human, but it is currently disabled.")

/mob/living/carbon/brain/verb/suicide() as null
	set hidden = 1
	return brain_suicide_review()

/mob/living/carbon/brain/proc/brain_suicide_review(confirm) as null

	if (stat == 2)
		to_chat(src, "You're already dead!")
		return

	if (!SSticker)
		to_chat(src, "You can't commit suicide before the game starts!")
		return

	if (STATE_GET(src, mob_misc, suiciding))
		to_chat(src, "You're already committing suicide! Be patient!")
		return

	if(isnull(confirm))
		open_request(src, /datum/prompt/choice/suicide_review, PROC_REF(brain_suicide_answered), answerer = src, question = "Are you sure you want to commit suicide?", title = "Confirm Suicide", choices = list("Yes", "No"))
		return

	if(confirm == "Yes")
		STATE_SET(src, mob_misc, suiciding, 1)
		to_chat(exterior_viewers(loc),span_danger("[src]'s brain is growing dull and lifeless. It looks like it's lost the will to live."), type = MESSAGE_TYPE_WARNING)
		after(src, 5 SECONDS, PROC_REF(brain_suicide_ends))

/mob/living/silicon/ai/verb/suicide() as null
	set hidden = 1
	return ai_suicide_review()

/mob/living/silicon/ai/proc/ai_suicide_review(confirm) as null

	if (stat == 2)
		to_chat(src, "You're already dead!")
		return

	if (STATE_GET(src, mob_misc, suiciding))
		to_chat(src, "You're already committing suicide! Be patient!")
		return

	if(isnull(confirm))
		open_request(src, /datum/prompt/choice/suicide_review, PROC_REF(ai_suicide_answered), answerer = src, question = "Are you sure you want to commit suicide?", title = "Confirm Suicide", choices = list("Yes", "No"))
		return

	if(confirm == "Yes")
		STATE_SET(src, mob_misc, suiciding, 1)
		to_chat(exterior_viewers(src),span_danger("[src] is powering down. It looks like they're trying to commit suicide."), type = MESSAGE_TYPE_WARNING)
		death(0)

/mob/living/silicon/robot/verb/suicide() as null
	set hidden = 1
	return robot_suicide_review()

/mob/living/silicon/robot/proc/robot_suicide_review(confirm) as null

	if (stat == 2)
		to_chat(src, "You're already dead!")
		return

	if (STATE_GET(src, mob_misc, suiciding))
		to_chat(src, "You're already committing suicide! Be patient!")
		return

	if(isnull(confirm))
		open_request(src, /datum/prompt/choice/suicide_review, PROC_REF(robot_suicide_answered), answerer = src, question = "Are you sure you want to commit suicide?", title = "Confirm Suicide", choices = list("Yes", "No"))
		return

	if(confirm == "Yes")
		STATE_SET(src, mob_misc, suiciding, 1)
		to_chat(exterior_viewers(src),span_danger("[src] is powering down. It looks like they're trying to commit suicide."), type = MESSAGE_TYPE_WARNING)
		death(0)

/mob/living/carbon/brain/proc/brain_suicide_ends() as null
	death(0)
	STATE_SET(src, mob_misc, suiciding, 0)

/mob/living/carbon/brain/proc/brain_suicide_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	. = brain_suicide_apply(A)
	SStgui.update_uis(src)

/mob/living/carbon/brain/proc/brain_suicide_apply(datum/act/request/A) as null
	var/datum/request/ask = A.answer
	return brain_suicide_review(ask.value)

/mob/living/silicon/ai/proc/ai_suicide_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	. = ai_suicide_apply(A)
	SStgui.update_uis(src)

/mob/living/silicon/ai/proc/ai_suicide_apply(datum/act/request/A) as null
	var/datum/request/ask = A.answer
	return ai_suicide_review(ask.value)

/mob/living/silicon/robot/proc/robot_suicide_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	. = robot_suicide_apply(A)
	SStgui.update_uis(src)

/mob/living/silicon/robot/proc/robot_suicide_apply(datum/act/request/A) as null
	var/datum/request/ask = A.answer
	return robot_suicide_review(ask.value)

/datum/prompt/choice/suicide_review
	timeout = 0
	buttons = TRUE
