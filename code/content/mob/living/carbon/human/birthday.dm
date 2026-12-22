#define BIRTHDAY_AGE_YES "Level me up, baby"
#define BIRTHDAY_AGE_NO "No way, I'mma stay young forever"

/mob/living/carbon/human/proc/consider_birthday() as null
	var/bday_month = read_preference(/datum/preference/numeric/human/bday_month)
	var/bday_day = read_preference(/datum/preference/numeric/human/bday_day)
	if(!bday_month || !bday_day)	//If we don't have one of these set, don't worry about it
		return
	if(real_name != client?.prefs?.read_preference(/datum/preference/name/real_name))	//let's not celebrate the birthday of that weird mob we got dropped into
		return

	if(!(read_preference(/datum/preference/numeric/human/last_bday_note) < GLOB.world_time_year))	//you only get notified once a year
		return
	if((GLOB.world_time_month == bday_month) && (GLOB.world_time_day == bday_day))	//it is your birthday
		birthday(1)
	else if(GLOB.world_time_month > bday_month)	//your birthday was in a previous month
		birthday()
	else if((GLOB.world_time_month == bday_month) && (GLOB.world_time_day > bday_day))	//your birthday was earlier this month
		birthday()

/mob/living/carbon/human/proc/birthday(birthday = 0 as num) as null
	var/msg
	var/lastyear = read_preference(/datum/preference/numeric/human/last_bday_note)
	write_preference_directly(/datum/preference/numeric/human/last_bday_note, GLOB.world_time_year, WRITE_PREF_MANUAL)	//We only want to ask once a year per character, this persists, update early in case of shenanigans
	if(birthday)	//woo
		msg = "Today is your birthday! Do you want to increase your character's listed age?"
		/*
		*/
	else
		msg = "Your birthday has passed! Do you want to increase your character's listed age?"	//sad, but thus is the life of an adult
	open_request(src, /datum/prompt/choice/birthday, PROC_REF(birthday_answered), answerer = src, question = msg, title = "BIRTHDAY! ([read_preference(/datum/preference/numeric/human/bday_month)]/[read_preference(/datum/preference/numeric/human/bday_day)])", lastyear = lastyear)

/// "Increase your age?" Both original buttons answer; closing the window cancels.
/datum/prompt/choice/birthday
	buttons = TRUE
	timeout = 0
	var/lastyear //: num|null

/datum/prompt/choice/birthday/prepare(datum/act/A)
	. = ..()
	var/static/list/birthday_answers /*: list(text) */ = list(BIRTHDAY_AGE_YES, BIRTHDAY_AGE_NO)
	choices = birthday_answers

/mob/living/carbon/human/proc/birthday_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/birthday/ask = A.answer
	var/lastyear = num_or_null(ask.lastyear)
	if(ask.value == BIRTHDAY_AGE_YES)
		if(lastyear == 0)	//We've never been asked, so let's just assume you were keeping track before now and only add 1
			bio.age = bio.age + (1)
		else
			var/howmuch = GLOB.world_time_year - lastyear
			bio.age = bio.age + (howmuch)
		to_chat(src, span_notice("You are now [bio.age]! Happy birthday!"))
		write_preference_directly(/datum/preference/numeric/human/age, bio.age, WRITE_PREF_MANUAL)	//Set the age on the character sheet

	SScharacter_setup.queue_preferences_save(client?.prefs)

#undef BIRTHDAY_AGE_YES
#undef BIRTHDAY_AGE_NO
