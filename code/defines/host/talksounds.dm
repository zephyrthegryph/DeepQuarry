#define DEFAULT_TALK_SOUNDS GLOB.talk_sound

/proc/get_talk_sound(voice_sound as text) as /list /*returns: list(/file)*/
	if(!voice_sound)
		return DEFAULT_TALK_SOUNDS
	return SSsounds.ready().talk_sound(voice_sound)
