// Poppy possum port — the alarm-word-trigger possum that play-dead'd on
// hearing words like "fire", "breach", "blob", "delaminat", etc.

/mob/living/simple_mob/animal/passive/opossum/poppy
	var/static/list/aaa_words = list( //: list(text)
		"delaminat",
		"meteor",
		"fire",
		"breach",
		"loose",
		"level 7",
		"level seven",
		"biohazard",
		"blob",
		"vine",
	)

/mob/living/simple_mob/animal/passive/opossum/poppy/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	. = ..()
	if(!speaker || !speaker.client || speaker == src)
		return
	var/message = multilingual_to_message(message_pieces)
	after(src, rand(1 SECOND, 3 SECONDS), PROC_REF(poppy_check_keywords), with = list(message))

/mob/living/simple_mob/animal/passive/opossum/poppy/proc/poppy_check_keywords(message as text) as null
	if(client || stat != CONSCIOUS)
		return
	message = lowertext(message)
	for(var/aaa in aaa_words)
		if(findtext(message, aaa))
			respond_to_damage()
			return
