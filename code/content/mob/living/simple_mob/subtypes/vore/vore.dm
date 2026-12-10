/mob/living/simple_mob/vore

/mob/living/simple_mob
	var/nameset as num|null
	var/limit_renames = TRUE as num
	var/copy_prefs_to_mob = TRUE as num

/mob/living/simple_mob/Login()
	. = ..()

	if(copy_prefs_to_mob)
		login_prefs()

/mob/living/proc/login_prefs()

	identity().set_ooc_notes(text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes)))
	identity().ooc_notes_likes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes_likes))
	identity().ooc_notes_dislikes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes_dislikes))
	identity().ooc_notes_favs = text_or_null(read_preference(/datum/preference/text/living/ooc_notes_favs))
	identity().ooc_notes_maybes = text_or_null(read_preference(/datum/preference/text/living/ooc_notes_maybes))
	identity().ooc_notes_style = num_or_null(read_preference(/datum/preference/toggle/living/ooc_notes_style))
	STATE_SET(src, spont_belly, spont_belly_rear, client.prefs_vr.spont_belly_rear)
	STATE_SET(src, spont_belly, spont_belly_left, client.prefs_vr.spont_belly_left)
	STATE_SET(src, spont_belly, spont_belly_front, client.prefs_vr.spont_belly_front)
	STATE_SET(src, spont_belly, spont_belly_right, client.prefs_vr.spont_belly_right)
	STATE_SET(src, movable_misc, autotransferable, client.prefs_vr.autotransferable)
	pref_apply_saved(vore_prefs, client.prefs_vr.prefs)

/mob/living/simple_mob/proc/set_name()
	set name = "Set Name"
	set desc = "Sets your mobs name. You only get to do this once."
	if(limit_renames && nameset)
		to_chat(src, span_userdanger("You've already set your name. Ask an admin to toggle \"nameset\" to 0 if you really must."))
		return
	open_request(src, /datum/prompt/text, PROC_REF(name_set_entered), answerer = src, title = "Name set", question = "Set your name. You only get to do this once. Max 52 chars.", max_len = MAX_NAME_LEN, encode = FALSE, name_text = TRUE, timeout = 0)

/mob/living/simple_mob/proc/name_set_entered(datum/act/request/A)
	if(!A.answer)
		return
	var/newname = A.answer.value
	newname = sanitizeSafe(newname, MAX_NAME_LEN)
	if(limit_renames && nameset)
		return
	if (newname)
		name = newname
		set_voice_name(newname)
		set_nameset(1)

/mob/living/simple_mob/proc/set_desc()
	set name = "Set Description"
	set desc = "Set your description."
	open_request(src, /datum/prompt/text, PROC_REF(desc_set_entered), answerer = src, title = "Description set", question = "Set your description. Max 4096 chars.", multiline = TRUE, encode = FALSE, timeout = 0)

/mob/living/simple_mob/proc/desc_set_entered(datum/act/request/A)
	if(!A.answer)
		return
	var/newdesc = A.answer.value
	newdesc = sanitizeSafe(newdesc, MAX_MESSAGE_LEN)
	if(newdesc)
		desc = newdesc

/mob/living/simple_mob/proc/choose_gender()
	set name = "Set Gender"
	set desc = "Set your gender."
	open_request(src, /datum/prompt/choice, PROC_REF(gender_set_chosen), answerer = src, title = "Set Gender", question = "Please select a gender:", choices = list(FEMALE, MALE, NEUTER, PLURAL), timeout = 0)

/mob/living/simple_mob/proc/gender_set_chosen(datum/act/request/A)
	if(!A.answer)
		return
	var/newgender = A.answer.value
	set_gender(newgender)

/mob/living/simple_mob/vore/aggressive

CAPABILITIES(/mob/living/simple_mob/vore/aggressive)
	configure(mob_movement(bump = HEAVY))

