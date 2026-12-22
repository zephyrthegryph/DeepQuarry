// Voice command handlers — restores the on_hear_say overrides that lived on
// deleted /datum/ai_holder/.../on_hear_say subtypes.
//
// Each mob type re-opens hear_say to handle its keywords. The brain is not
// involved (voice commands aren't combat decisions); the mob just listens
// for specific phrases and reacts.

// ---------------------------------------------------------------------------
// Helper — delayed say with 1-3 second jitter, mirroring the legacy delayed_say.
// ---------------------------------------------------------------------------
/proc/voice_reply(mob/living/who, list/options /*: list(text) */, mob/listener) as null
	if(!who || !length(options))
		return
	after(who, rand(0.5 SECONDS, 1.5 SECONDS), TYPE_PROC_REF(/mob, say), with = list(pick(options)))

// ---------------------------------------------------------------------------
// Parrot — repeat-everything mimicry.
// ---------------------------------------------------------------------------
/mob/living/simple_mob/animal/parrot/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	. = ..()
	if(stat || client || !say_list || !speaker || speaker == src)
		return
	var/message = multilingual_to_message(message_pieces)
	if(!message)
		return
	say_list.speak |= message

// ---------------------------------------------------------------------------
// Cookiegirl — sweet replies to specific food-themed questions.
// ---------------------------------------------------------------------------
/mob/living/simple_mob/vore/cookiegirl/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	. = ..()
	if(!speaker || !speaker.client || speaker == src)
		return
	var/message = multilingual_to_message(message_pieces)
	if(findtext(message, "Can I eat you?"))
		voice_reply(src, list("Do you really wanna eat someone as sweet as me~?"), speaker)
	if(findtext(message, "You look tasty."))
		voice_reply(src, list("Awww, thank you~!"), speaker)
	if(findtext(message, "Can I serve you to the crew?"))
		voice_reply(src, list("If I have a backup, sure!"), speaker)

// ---------------------------------------------------------------------------
// Wolfgirl — long list of canned responses.
// ---------------------------------------------------------------------------
/mob/living/simple_mob/vore/wolfgirl/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	. = ..()
	if(!speaker || !speaker.client || speaker == src)
		return
	var/message = multilingual_to_message(message_pieces)
	if(findtext(message, "hello") || findtext(message, "hi") || findtext(message, "greetings"))
		voice_reply(src, list("Heya!", "Hey!"), speaker)
	if(findtext(message, "Are you a dog?"))
		voice_reply(src, list("Who, me?! No! Stop saying that!"), speaker)
	if(findtext(message, "Awoo?"))
		voice_reply(src, list("Awoo."), speaker)
	if(findtext(message, "Awoo!"))
		voice_reply(src, list("AwooooOOOOooo!"), speaker)
	if(findtext(message, "Awoo."))
		voice_reply(src, list("Awoo?"), speaker)
	if(findtext(message, "Nice hat"))
		voice_reply(src, list("Thanks my grandma made it for me."), speaker)
	if(findtext(message, "What's your phone number?"))
		voice_reply(src, list("Five six seven oh nine! Wait, who are you?"), speaker)
	if(findtext(message, "Are you horny?"))
		voice_reply(src, list("No! I'm just hyperactive!"), speaker)
	if(findtext(message, "Good girl"))
		voice_reply(src, list("Aww thanks... Wait, I'm not a dog!"), speaker)
	if(findtext(message, "Fuyu"))
		voice_reply(src, list("You know my sister?!", "Is she causing problems again?"), speaker)

// ---------------------------------------------------------------------------
// Vore-aggressive say_aggro mobs (leaper et al) — getting addressed promotes
// the speaker to a personal HOSTILE entry, triggering the brain to engage.
// Mirrors the legacy say_aggro/on_hear_say give_target/set_stance(STANCE_FIGHT).
// ---------------------------------------------------------------------------
/mob/living/simple_mob/vore/leaper/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	. = ..()
	if(client || !speaker || !speaker.client)
		return
	if(!isliving(speaker))
		return
	if(!pref_allowed(speaker, src, PREF_DEVOUR, PREF_ROLE_PREY) || !pref_allowed(speaker, src, PREF_MOB_VORE, PREF_ROLE_PREY) || !pref_allowed(speaker, src, PREF_SPONT_PREY, PREF_ROLE_PREY))
		return
	if(speaker.z != z)
		return
	ai_brain?.give_target(speaker, TRUE)

// ---------------------------------------------------------------------------
// Catslug — "psps" triggers a follow; everything else echoes (like parrot).
// ---------------------------------------------------------------------------
/mob/living/simple_mob/vore/alienanimals/catslug/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	. = ..()
	if(client || !speaker || !speaker.client)
		return
	var/message = multilingual_to_message(message_pieces)
	if(findtext(message, "psps") && ai_brain && !ai_brain.primary_target())
		ai_brain.set_follow(speaker)
	if(stat || !say_list || !message || speaker == src)
		return
	say_list.speak |= message

// Horrible variant follows on "psps" OR while idle (the original quirk).
/mob/living/simple_mob/vore/alienanimals/catslug/horrible/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	. = ..()
	if(client || !speaker || !speaker.client)
		return
	var/message = multilingual_to_message(message_pieces)
	if((findtext(message, "psps") || (ai_brain && !ai_brain.primary_target())) && ai_brain)
		ai_brain.set_follow(speaker)
	if(stat || !say_list || !message || speaker == src)
		return
	say_list.speak |= message
