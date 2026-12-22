ADMIN_VERB(change_human_appearance_admin, R_FUN, "Change Mob Appearance - Admin", "Allows you to change the mob appearance.", ADMIN_CATEGORY_EVENTS)
	if(QDELETED(user.mob))
		return
	open_request(src, /datum/prompt/choice/admin_appearance_target, PROC_REF(appearance_target_answered), answerer = user.mob, choices = REGISTRY_MEMBERS(REGISTRY_HUMANS))

ADMIN_VERB(change_human_appearance_self, R_FUN, "Change Mob Appearance - Self", "Allows the mob to change its appearance.", ADMIN_CATEGORY_EVENTS)
	open_request(src, /datum/prompt/choice/admin_self_appearance_target, PROC_REF(self_appearance_target_answered), answerer = user.mob, title = "Change Mob Appearance - Self", choices = REGISTRY_MEMBERS(REGISTRY_HUMANS))

/datum/prompt/choice/admin_self_appearance_target
	value = null //: /mob/living/carbon/human|null
	parent_type = /datum/prompt/choice/admin_appearance_target

/datum/prompt/choice/admin_self_appearance_target/recheck_extra()
	. = ..()
	if(.)
		return
	if(isnull(value))
		return
	var/mob/living/carbon/human/human_target = value
	if(!human_target.client)
		return "The selected human has no client."

/datum/admin_verb/change_human_appearance_self/proc/self_appearance_target_answered(datum/act/request/context) as null
	var/mob/living/carbon/human/human_target = context.request.value
	if(!context.answer)
		if(!isnull(context.request.value) && istype(human_target) && !QDELETED(human_target) && !human_target.client)
			to_chat(human_target, span_filter_warning("Only mobs with clients can alter their own appearance."))
		return
	open_request(src, /datum/prompt/choice/admin_self_appearance_whitelist, PROC_REF(self_appearance_whitelist_answered), answerer = context.request.answerer, subject = human_target, question = "Do you wish for [human_target] to be allowed to select non-whitelisted races?")
	feedback_add_details("admin_verb","CMAS") // The legacy verb records feedback when it opens this prompt as well as when answered.


/datum/prompt/choice/admin_self_appearance_whitelist
	rights = R_FUN
	timeout = 0
	title = "Alter Mob Appearance"
	choices = list("Yes","No","Cancel")
	buttons = TRUE
	recheck_on_open = TRUE

/datum/prompt/choice/admin_self_appearance_whitelist/recheck_extra()
	. = ..()
	if(.)
		return
	var/mob/living/carbon/human/human_target = subject
	if(!istype(human_target) || QDELETED(human_target))
		return "The selected human is no longer available."
	if(!human_target.client)
		return "The selected human has no client."

/datum/admin_verb/change_human_appearance_self/proc/self_appearance_whitelist_answered(datum/act/request/context) as null
	var/mob/living/carbon/human/human_target = context.request.subject
	if(!context.answer)
		if(!isnull(context.request.value) && istype(human_target) && !QDELETED(human_target) && !human_target.client)
			to_chat(human_target, span_filter_warning("Only mobs with clients can alter their own appearance."))
		return
	var/mob/user = context.request.answerer
	switch(context.answer.value)
		if("Yes")
			log_and_message_admins("has allowed [human_target] to change [human_target.p_their()] appearance, without whitelisting of races.", user)
			human_target.change_appearance(APPEARANCE_ALL, human_target, check_species_whitelist = 0)
		if("No")
			log_and_message_admins("has allowed [human_target] to change [human_target.p_their()] appearance, with whitelisting of races.", user)
			human_target.change_appearance(APPEARANCE_ALL, human_target, check_species_whitelist = 1)
	feedback_add_details("admin_verb","CMAS") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!

ADMIN_VERB(editappear, R_FUN, "Edit Appearance", "Edit a human's apperance.", ADMIN_CATEGORY_FUN_EVENT_KIT)
	var/mob/answerer = user.mob
	if(QDELETED(answerer))
		return
	var/datum/admin_edit_appearance_review/review = new
	rel_set(review, nameof(review.actor), answerer)
	review.client_ckey = user.ckey
	review.ask_next()

/datum/admin_edit_appearance_review
	var/mob/actor
	var/mob/living/carbon/human/target
	var/client_ckey as text|null
	var/stage = 0 as num
	var/new_facial as text|null
	var/new_hair as text|null
	var/new_eyes as text|null
	var/new_skin as text|null
	var/new_hstyle as text|null
	var/new_fstyle as text|null
	var/new_gender //: text|null

CAPABILITIES(/datum/admin_edit_appearance_review)
	ref_one(nameof(actor), /mob)
	ref_one(nameof(target), /mob/living/carbon/human)

/datum/admin_edit_appearance_review/proc/refusal() as text
	if(QDELETED(actor) || !GLOB.directory[client_ckey])
		return "participant is gone"
	return stage && QDELETED(target) ? "target is gone" : null

/datum/admin_edit_appearance_review/proc/retire() as null
	spent(src)

/datum/admin_edit_appearance_review/proc/ask_next() as null
	var/client/user = GLOB.directory[client_ckey]
	rel_set(src, nameof(actor), user.mob)
	switch(stage)
		if(0)
			open_request(src, /datum/prompt/choice/admin_edit_target, PROC_REF(answered), answerer = actor, choices = REGISTRY_MEMBERS(REGISTRY_HUMANS))
		if(1)
			open_request(src, /datum/prompt/choice/admin_edit_confirm, PROC_REF(answered), answerer = actor)
		if(2)
			open_request(src, /datum/prompt/color/admin_edit_new_facial, PROC_REF(answered), answerer = actor)
		if(3)
			open_request(src, /datum/prompt/color/admin_edit_new_hair, PROC_REF(answered), answerer = actor)
		if(4)
			open_request(src, /datum/prompt/color/admin_edit_new_eyes, PROC_REF(answered), answerer = actor)
		if(5)
			open_request(src, /datum/prompt/color/admin_edit_new_skin, PROC_REF(answered), answerer = actor)
		if(6)
			open_request(src, /datum/prompt/choice/admin_edit_new_hstyle, PROC_REF(answered), answerer = actor, choices = GLOB.hair_styles_list)
		if(7)
			open_request(src, /datum/prompt/choice/admin_edit_new_fstyle, PROC_REF(answered), answerer = actor, choices = GLOB.facial_hair_styles_list)
		if(8)
			open_request(src, /datum/prompt/choice/admin_edit_new_gender, PROC_REF(answered), answerer = actor)

/datum/admin_edit_appearance_review/proc/answered(datum/act/request/context) as null
	var/datum/result/result = safe_call(PROC_REF(continue_edit), context)
	if(!result.ok)
		stack_trace("[type] continue_edit: [result.error]")
		retire()

/datum/admin_edit_appearance_review/proc/continue_edit(datum/act/request/context) as null
	if(!context.answer)
		retire()
		return
	switch(stage)
		if(0)
			rel_set(src, nameof(target), context.request.value)
		if(1)
			if(context.request.value != "Yes")
				retire()
				return
		if(2)
			new_facial = text_or_null(context.request.value)
		if(3)
			new_hair = text_or_null(context.request.value)
		if(4)
			new_eyes = text_or_null(context.request.value)
		if(5)
			new_skin = text_or_null(context.request.value)
		if(6)
			new_hstyle = text_or_null(context.request.value)
		if(7)
			new_fstyle = text_or_null(context.request.value)
		if(8)
			new_gender = text_or_null(context.request.value)
	stage++
	replay_prefix()
	if(stage < 10)
		ask_next()
		return
	finish_edit()
	retire()

/datum/admin_edit_appearance_review/proc/replay_prefix() as null
	var/mob/living/carbon/human/target_human = target
	if(stage >= 3 && new_facial)
		target_human.looks.set_facial_color(new_facial)

	if(stage >= 4 && new_hair)
		target_human.looks.set_hair_color(new_hair)

	if(stage >= 5 && new_eyes)
		target_human.looks.set_eyes_color(new_eyes)

	if(stage >= 6 && new_skin)
		target_human.looks.set_skin_color(new_skin)

	// hair
	if(stage >= 7 && new_hstyle)
		target_human.looks.set_hair_style(new_hstyle)

	// facial hair
	if(stage >= 8 && new_fstyle)
		target_human.looks.set_facial_style(new_fstyle)

	if(stage >= 9 && new_gender)
		target_human.set_biological_gender(new_gender)


/datum/admin_edit_appearance_review/proc/finish_edit() as null
	var/mob/living/carbon/human/target_human = target
	target_human.update_dna(target_human)

/datum/prompt/choice/admin_edit_target
	value = null //: /mob/living/carbon/human|null
	rights = R_FUN
	timeout = 0
	question = "Select mob."
	title = "Edit Appearance"
	recheck_on_open = TRUE

/datum/prompt/choice/admin_edit_target/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	var/reason = review.refusal()
	if(reason)
		return reason
	if(!isnull(value))
		var/mob/living/carbon/human/picked = value
		return QDELETED(picked) ? "target is gone" : null

/datum/prompt/choice/admin_edit_confirm
	rights = R_FUN
	timeout = 0
	question = "Are you sure you wish to edit this mob's appearance? Skrell, Unathi, Tajaran can result in unintended consequences."
	title = "Danger!"
	choices = list("Yes","No")
	buttons = TRUE
	recheck_on_open = TRUE

/datum/prompt/choice/admin_edit_confirm/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	return review.refusal()

/datum/prompt/color/admin_edit_new_facial
	rights = R_FUN
	timeout = 0
	question = "Please select facial hair color."
	title = "Character Generation"
	recheck_on_open = TRUE

/datum/prompt/color/admin_edit_new_facial/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	return review.refusal()

/datum/prompt/color/admin_edit_new_hair
	rights = R_FUN
	timeout = 0
	question = "Please select hair color."
	title = "Character Generation"
	recheck_on_open = TRUE

/datum/prompt/color/admin_edit_new_hair/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	return review.refusal()

/datum/prompt/color/admin_edit_new_eyes
	rights = R_FUN
	timeout = 0
	question = "Please select eye color."
	title = "Character Generation"
	recheck_on_open = TRUE

/datum/prompt/color/admin_edit_new_eyes/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	return review.refusal()

/datum/prompt/color/admin_edit_new_skin
	rights = R_FUN
	timeout = 0
	question = "Please select body color. This is for Tajaran, Unathi, and Skrell only!"
	title = "Character Generation"
	recheck_on_open = TRUE

/datum/prompt/color/admin_edit_new_skin/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	return review.refusal()

/datum/prompt/choice/admin_edit_new_hstyle
	rights = R_FUN
	timeout = 0
	question = "Select a hair style"
	title = "Grooming"
	recheck_on_open = TRUE

/datum/prompt/choice/admin_edit_new_hstyle/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	return review.refusal()

/datum/prompt/choice/admin_edit_new_fstyle
	rights = R_FUN
	timeout = 0
	question = "Select a facial hair style"
	title = "Grooming"
	recheck_on_open = TRUE

/datum/prompt/choice/admin_edit_new_fstyle/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	return review.refusal()

/datum/prompt/choice/admin_edit_new_gender
	rights = R_FUN
	timeout = 0
	question = "Please select gender."
	title = "Character Generation"
	choices = list("Male","Female","Neuter")
	buttons = TRUE
	recheck_on_open = TRUE

/datum/prompt/choice/admin_edit_new_gender/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_edit_appearance_review/review = owner
	return review.refusal()

/datum/admin_verb/change_human_appearance_admin/proc/appearance_target_answered(datum/act/request/context) as null
	if(!context.answer)
		return
	open_appearance_editor(context)

/datum/admin_verb/change_human_appearance_admin/proc/open_appearance_editor(datum/act/request/context) as null
	var/mob/living/carbon/human/target_human = context.request.value
	var/mob/user = context.request.answerer
	log_and_message_admins("is altering the appearance of [target_human].", user)
	target_human.change_appearance(APPEARANCE_ALL, user, check_species_whitelist = 0, state = ADMIN_STATE(R_FUN))
	feedback_add_details("admin_verb","CHAA") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!

/datum/prompt/choice/admin_appearance_target
	rights = R_FUN
	timeout = 0
	title = "Change Mob Appearance - Admin"
	question = "Select mob."
	recheck_on_open = TRUE

/datum/prompt/choice/admin_appearance_target/recheck_extra()
	. = ..()
	if(.)
		return
	if(isnull(value))
		return
	if(!istype(value, /mob/living/carbon/human))
		return "The selected human is no longer available."
	var/mob/living/carbon/human/picked = value
	if(QDELETED(picked))
		return "The selected human is no longer available."

