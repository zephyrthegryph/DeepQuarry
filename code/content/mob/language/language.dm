#define SCRAMBLE_CACHE_LEN 20

/*
	Datum based languages. Easily editable and modular.
*/

/datum/language
	var/name = "an unknown language" as text  // Fluff name of language if any.
	var/desc = "A language." as text          // Short description for 'Check Languages'.
	var/speech_verb = "says" as text          // 'says', 'hisses', 'farts'.
	var/ask_verb = "asks" as text             // Used when sentence ends in a ?
	var/exclaim_verb = "exclaims" as text     // Used when sentence ends in a !
	var/whisper_verb as text|null                  // Optional. When not specified speech_verb + quietly/softly is used instead.
	var/signlang_verb = list("signs", "gestures") /* list of emotes that might be displayed if this language has NONVERBAL or SIGNLANG flags */ //: list(text)
	var/signlang_verb_understood = list("signs") /* snowflake bs, used only for echo */ //: list(text)
	var/colour = "body" as text               // CSS style to use for strings in this language.
	var/key = "x" as text                     // Character used to speak in language eg. :o for Unathi.
	var/flags = NONE as num                     // Various language flags.
	var/native                        /* If set, non-native speakers will have trouble speaking. */ //: text|null
	var/list/syllables /* Used when scrambling text for a non-speaker. */ //: list(text)
	var/space_chance = 55 as num        // Likelihood of getting a space in the random scramble string
	var/machine_understands = 1 as num		  // Whether machines can parse and understand this language
	var/list/partial_understanding /* List of languages that can /somehwat/ understand it, format is: name = chance of understanding a word */ //: list(text = num)
	var/ignore_adverb = FALSE as num 		  // For inaudible languages that we dont want adverb for

/datum/language/proc/get_random_name(gender as text, name_count=2 as num, syllable_count=4 as num, syllable_divisor=2 as num) as text
	if(!syllables || !syllables.len)
		if(gender==FEMALE)
			return capitalize(pick(GLOB.first_names_female)) + " " + capitalize(pick(GLOB.last_names))
		else
			return capitalize(pick(GLOB.first_names_male)) + " " + capitalize(pick(GLOB.last_names))

	var/full_name = ""
	var/new_name = ""

	for(var/i = 0;i<name_count;i++)
		new_name = ""
		for(var/x = rand(FLOOR(syllable_count/syllable_divisor, 1),syllable_count);x>0;x--)
			new_name += pick(syllables)
		full_name += " [capitalize(lowertext(new_name))]"

	return "[trim(full_name)]"

/// Language name -> its list of remembered scrambles. Kept outside the language singletons: those are frozen definitions, this fills as languages are heard.
DECLARE_SHARED_CACHE(language_scramble_cache, GLOBAL_PROC_REF(build_language_scramble_cache), SC_NEVER) //: list(text = list(text = text))

/proc/build_language_scramble_cache(language_name) as /list /*returns: list(text = text)*/
	return list()

/datum/language/proc/get_scramble_cache() as /list /*returns: list(text = text)*/
	return CACHED(language_scramble_cache, name)

/* moved to its own file because it was edited so much.
/datum/language/proc/scramble(input, list/known_languages)
	var/understand_chance = 0
	for(var/datum/language/L in known_languages)
		if(partial_understanding && partial_understanding[L.name])
			understand_chance += partial_understanding[L.name]
		if(L.partial_understanding && L.partial_understanding[name])
			understand_chance += L.partial_understanding[name] * 0.5
	var/scrambled_text = ""
	var/list/words = splittext(input, " ")
	for(var/w in words)
		if(prob(understand_chance))
			scrambled_text += " [w] "
		else
			var/nword = scramble_word(w)
			var/ending = copytext(scrambled_text, length(scrambled_text)-1)
			if(findtext(ending,"."))
				nword = capitalize(nword)
			else if(findtext(ending,"!"))
				nword = capitalize(nword)
			else if(findtext(ending,"?"))
				nword = capitalize(nword)
			scrambled_text += nword
	scrambled_text = replacetext(scrambled_text,"  "," ")
	scrambled_text = capitalize(scrambled_text)
	scrambled_text = trim(scrambled_text)
	var/ending = copytext(scrambled_text, length(scrambled_text))
	if(ending == ".")
		scrambled_text = copytext(scrambled_text,1,length(scrambled_text)-1)

	var/input_ending = copytext(input, length(input))
	if(input_ending in list("!","?","."))
		scrambled_text += input_ending

	return scrambled_text

/datum/language/proc/scramble_word(input)
	var/list/scramble_cache = get_scramble_cache()
	if(!syllables || !syllables.len)
		return stars(input)

	// If the input is cached already, move it to the end of the cache and return it
	if(input in scramble_cache)
		var/n = scramble_cache[input]
		scramble_cache -= input
		scramble_cache[input] = n
		return n

	var/input_size = length(input)
	var/scrambled_text = ""
	var/capitalize = 0

	while(length(scrambled_text) < input_size)
		var/next = pick(syllables)
		if(capitalize)
			next = capitalize(next)
			capitalize = 0
		scrambled_text += next
		var/chance = rand(100)
		if(chance <= 5)
			scrambled_text += ". "
			capitalize = 1
		else if(chance > 5 && chance <= space_chance)
			scrambled_text += " "

	// Add it to cache, cutting old entries if the list is too long
	scramble_cache[input] = scrambled_text
	if(scramble_cache.len > SCRAMBLE_CACHE_LEN)
		scramble_cache.Cut(1, scramble_cache.len-SCRAMBLE_CACHE_LEN-1)

	return scrambled_text
*/

/datum/language/proc/format_message(message as text, verb as text) as text
	return span_message("<span class='[colour]'>[message]</span>")

/datum/language/proc/format_message_plain(message as text, verb as text) as text
	return "[capitalize(message)]"

/datum/language/proc/format_message_radio(message as text, verb as text) as text
	return "<span class='[colour]'>[capitalize(message)]</span>"

/datum/language/proc/get_talkinto_msg_range(message as text) as num
	// if you yell, you'll be heard from two tiles over instead of one
	return (copytext(message, length(message)) == "!") ? 2 : 1

/datum/language/proc/broadcast(mob/living/speaker,message as text,speaker_mask as text) as null
	speaker.log_talk("(HIVE) [message]", LOG_SAY)

	grant(speaker, granted_verb(/mob/proc/adjust_hive_range), src)

	if(!speaker_mask) speaker_mask = speaker.real_name
	message = "[get_spoken_verb(message)], \"[format_message(message, get_spoken_verb(message))]\""
	if(STATE_GET(speaker, mob_misc, hive_lang_range) == -1)
		var/turf/t = get_turf(speaker)
		for(var/mob/player in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			var/turf/b = get_turf(player)
			if (t.z == b.z)
				player.hear_broadcast(src, speaker, speaker_mask, message)
	else if(STATE_GET(speaker, mob_misc, hive_lang_range))
		var/turf/t = get_turf(speaker)
		for(var/mob/player in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			var/turf/b = get_turf(player)
			if(exterior_dist(t,b) <= STATE_GET(speaker, mob_misc, hive_lang_range))
				player.hear_broadcast(src, speaker, speaker_mask, message)
	else
		for(var/mob/player in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			player.hear_broadcast(src, speaker, speaker_mask, message)

/mob/proc/hear_broadcast(datum/language/language, mob/speaker, speaker_name as text, message as text) as null
	if((language in languages) && language.check_special_condition(src))
		var/msg = span_hivemind("[language.name], " + span_name("[speaker_name]") + " [message]")
		to_chat(src,msg)

/mob/new_player/hear_broadcast(datum/language/language, mob/speaker, speaker_name as text, message as text)
	return

/mob/observer/dead/hear_broadcast(datum/language/language, mob/speaker, speaker_name as text, message as text)
	if(speaker.name == speaker_name || antagHUD)
		to_chat(src, span_hivemind("[language.name], " + span_name("[speaker_name]") + " ([ghost_follow_link(speaker, src)]) [message]"))
	else
		to_chat(src, span_hivemind("[language.name], " + span_name("[speaker_name]") + " [message]"))

/datum/language/proc/check_special_condition(mob/other) as num
	return 1

/datum/language/proc/get_spoken_verb(msg_end as text) as text
	switch(msg_end)
		if("!")
			return exclaim_verb
		if("?")
			return ask_verb
	return speech_verb

/datum/language/proc/can_speak_special(mob/speaker) /*returns: num|/obj/item/organ/external/hand*/
	. = TRUE
	if(name != "Noise")	// Audible Emotes
		if(ishuman(speaker))
			var/mob/living/carbon/human/H = speaker
			if(H.species.has_organ[O_VOICE] && !(flags & SIGNLANG) && !(flags & NONVERBAL)) // Does the species need a voicebox? Is the language even spoken?
				var/obj/item/organ/internal/voicebox/vocal = H.organ_in(O_VOICE)
				if(!vocal || vocal.is_broken() || vocal.mute)
					return FALSE

			if(src.name in H.species.assisted_langs)
				. = FALSE
				var/obj/item/organ/internal/voicebox/vox = locate_in_list(H.internal_organ_list(), /obj/item/organ/internal/voicebox)	// Only voiceboxes for now. Maybe someday it'll include other organs, but I'm not that clever
				if(vox)
					if(!vox.is_broken() && (src in vox.assists_languages))
						. = TRUE

// Language handling.
/mob/proc/add_language(language as text) as num

	var/datum/language/new_language = GLOB.all_languages[language]

	if(!istype(new_language) || (new_language in languages))
		return 0

	add_languages(new_language)
	sync_language_state()
	if(new_language.flags & HIVEMIND)
		grant(src, granted_verb(/mob/proc/adjust_hive_range), new_language)

	return 1

/mob/proc/remove_language(rem_language as text) as num
	var/datum/language/L = GLOB.all_languages[rem_language]
	. = (L in languages)
	var/prefix = get_custom_prefix_by_lang(src, L)
	if(prefix)
		remove_language_keys(prefix)
	remove_languages(L)
	sync_language_state()

/// Brings the MOB_STATE_KNOWS_LANGUAGE key in line with the languages list (call after any write to the list).
/mob/proc/sync_language_state() as null
	var/knows = length(languages) > 0
	if(mob_state_knows_language(src) != knows)
		key_set(src, MOB_STATE_KNOWS_LANGUAGE, knows)

/mob/living/remove_language(rem_language /*: /datum/language|text */)
	var/datum/language/L = GLOB.all_languages[rem_language]
	if(default_language == L)
		rel_set(src, nameof(default_language), null)
	return ..()

// Can we speak this language, as opposed to just understanding it?
/mob/proc/can_speak(datum/language/speaking) as num
//Prevents someone from speaking a null language.
	if(!speaking)
		log_runtime("[src] attempted to speak a null language.")
		return 0

	if(speaking == GLOB.all_languages["Noise"])
		return 1

	if (only_species_language && speaking != GLOB.all_languages[species_language])
		return 0

	if(speaking.can_speak_special(src))
		if(universal_speak)
			return 1
		if(speaking && (speaking.flags & INNATE))
			return 1
		if(speaking in src.languages)
			return 1
	return 0

/// What a language is spoken with unless a character edits it: the one prefix it has by default.
/proc/language_default_prefix(datum/language/L) as text
	return ",[L.key]"

/// Why a string can't be a language prefix, or null when it can. A prefix is 2 to 4 characters typed at the start of a word, so it must not
/// read as a word, a radio key (; : .), a say mode (! * ^) or formatting (+ | _). tgui's languageKeyProblem applies the same rule.
/proc/language_prefix_problem(prefix as text) as text
	if(!istext(prefix))
		return "a language prefix is text"
	var/size = length_char(prefix)
	if(size < 2 || size > 4)
		return "a language prefix is 2 to 4 characters"
	if(findtext(prefix, " "))
		return "a language prefix has no spaces"
	var/first = copytext_char(prefix, 1, 2)
	if(contains_az09(first) || (first in list(";", ":", ".", "!", "*", "^", "+", "|", "_", "<", ">", "&", "\"", "'")))
		return "a language prefix can't start with a letter, a digit or [first == " " ? "that" : first]"
	return null

/// A saved key from before prefixes were whole strings is one character: it was typed after a comma.
/proc/language_migrate_prefix(saved as text) as text
	return length_char(saved) == 1 ? ",[saved]" : saved

/// Re-checked on the answer: the answerer still knows the language.
/datum/prompt/text/language_key
	title = "Language Key"
	timeout = 0
	var/datum/language/language

CAPABILITIES(/datum/prompt/text/language_key)
	ref_one(nameof(language), /datum/language)

/datum/prompt/text/language_key/prepare(datum/act/A)
	..()
	var/datum/language/captured_language = language
	rel_clear(src, nameof(language))
	rel_set(src, nameof(language), captured_language)
	if(captured_language)
		question = "Input a new prefix for [captured_language.name]"
		default = text_or_null(get_custom_prefix_by_lang(answerer, captured_language))

/datum/prompt/text/language_key/recheck_extra()
	var/reason = ..()
	if(reason)
		return reason
	if(QDELETED(language))
		return "gone"
	return (language in answerer.languages) ? null : "language lost"

/proc/transfer_languages(mob/source, mob/target, except_flags as num) as null
	for(var/datum/language/L in source.languages)
		if(L.flags & except_flags)
			continue
		target.add_language(L.name)
		for(var/key in source.language_keys)
			if(L == source.language_keys[key])
				if(!(key in target.language_keys))
					target.set_language_keys_at(key, L)

/proc/get_custom_prefix_by_lang(mob/our_mob, language /*: /datum/language */) as text
	if(!our_mob || !our_mob.language_keys.len || !language)
		return

	for(var/key in our_mob.language_keys)
		if(our_mob.language_keys[key] == language)
			return key

#undef SCRAMBLE_CACHE_LEN


#define SCRAMBLE_CACHE_LEN 40
//basically, how many words can it store that it remembers to use? Upped from 20 to 40, because 20 is very s m a l l

/datum/language/proc/partial_scramble(input as text, capitalize = FALSE as num) as text
	if(!syllables || !syllables.len)
		return capitalize ? capitalize(input) : input

	var/static/regex/punctuation = new/regex(@"([.,?!-]+)$")
	var/static/regex/prefixpunct = new/regex(@"^([.,?!-]+)")
	var/found = punctuation.Find(input)
	var/input_ending /*: text */ = ""
	if (found)
		input_ending = punctuation.match
		input = copytext_char(input, 1, found)
	var/foundprefix = prefixpunct.Find(input)
	var/input_start /*: text */ = ""
	if (foundprefix)
		input_start = prefixpunct.match
		input = copytext_char(input, 1+length(prefixpunct.match))

	var/input_size = length(input)
	var/picked = pick(syllables)

	if (length(picked) < input_size)
		var/pos = rand(1, input_size-length(picked))
		input = splicetext_char(input, pos, pos+length(picked), picked)

	if (capitalize)
		input = capitalize(input)

	return input_start + input + input_ending

/datum/language/proc/scramble(input as text, list/known_languages /*: list(/datum/language) */) as text
	var/understand_chance = 0
	for(var/datum/language/L in known_languages)
		if(partial_understanding && partial_understanding[L.name])
			understand_chance += partial_understanding[L.name]
		if(L.partial_understanding && L.partial_understanding[name])
			understand_chance += L.partial_understanding[name] * 0.5
	var/scrambled_text = ""
	var/list/words /*: list(text) */ = splittext(input, " ")
	for(var/w in words)
		if(w == "") continue
		var/nword = w
		var/ending = copytext(scrambled_text, length(scrambled_text)-1)
		var/capitalize = FALSE
		if(findtext(ending,".") || findtext(ending,"!") || findtext(ending,"?"))
			capitalize = TRUE
		if(prob(understand_chance))
			if (prob(100-(understand_chance*1.5)))
				nword = partial_scramble(w, capitalize)
		else
			nword = scramble_word(w, capitalize)
		scrambled_text += " " + nword
	var/static/regex/commadrift = new/regex(@"(\w) +([,?!.]+[^\w]*)", "g") //basically captures two groups- the last letter of a word, and any punctuation that comes after [one or more] grammatically incorrect spaces. Such as "Once  ?", it captures "e" and "?"
	var/static/regex/multispace = new/regex(@" +", "g")
	scrambled_text = multispace.Replace(scrambled_text, " ")
	scrambled_text = trim(scrambled_text)
	scrambled_text = capitalize(scrambled_text)
	scrambled_text = commadrift.Replace(scrambled_text, "$1$2") //with the above example, "Once  ?" will be turned into "Once?" with this replacement - this is here because of weird issues that happen when scrambling sometimes

	return scrambled_text

/datum/language/proc/scramble_word(input as text, capitalize = FALSE as num) as text
	var/list/scramble_cache = get_scramble_cache()
	if(!syllables || !syllables.len)
		return capitalize ? capitalize(stars(input)) : stars(input)

	var/static/regex/punctuation = new/regex(@"([.,?!-]+)$")
	var/static/regex/prefixpunct = new/regex(@"^([.,?!-]+)")
	var/found = punctuation.Find(input)
	var/input_ending /*: text */ = ""
	if (found)
		input_ending = punctuation.match
		input = copytext_char(input, 1, found)
	var/foundprefix = prefixpunct.Find(input)
	var/input_start /*: text */ = ""
	if (foundprefix)
		input_start = prefixpunct.match
		input = copytext_char(input, 1+length(prefixpunct.match))

	// If the input is cached already, move it to the end of the cache and return it
	var/k = lowertext(input)
	if(k in scramble_cache)
		var/n = scramble_cache[k]
		scramble_cache -= input
		scramble_cache[k] = n
		if (capitalize)
			n = capitalize(n)
		return input_start + n + input_ending

	var/input_size = length(input)
	var/scrambled_text = ""

	while(length(scrambled_text) < input_size)
		var/next = pick(syllables)
		scrambled_text += next
		if(rand(1,100) <= space_chance && length(scrambled_text) + 1 < input_size)
			scrambled_text += " "

	// Add it to cache, cutting old entries if the list is too long
	scramble_cache[k] = scrambled_text
	if(scramble_cache.len > SCRAMBLE_CACHE_LEN)
		scramble_cache.Cut(1, scramble_cache.len-SCRAMBLE_CACHE_LEN+1)

	if (capitalize)
		scrambled_text = capitalize(scrambled_text)

	return input_start + scrambled_text + input_ending

#undef SCRAMBLE_CACHE_LEN
