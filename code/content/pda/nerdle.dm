#define NERDLE_NO 0
#define NERDLE_YES 1
#define NERDLE_CLOSE 2

/datum/data/pda/app/nerdle
	name = "Nerdle"
	icon = "child-reaching" //yipee!
	notify_icon = "child-combatant"
	title = "Nerdle™️ V0.8"
	template = "pda_nerdle"

	var/target_word //: text|null
	var/list/guesses /* raw text input for guesses */ //: list(text)

	var/list/serialized_guesses /* shortcut for tgui serialization */ //: list(list(json))

	var/max_guesses = 6 as num

	var/completed = FALSE as num
	var/failure = FALSE as num


/datum/data/pda/app/nerdle/start()
	. = ..()
	set_target_word(nerdle_target_word())

/datum/data/pda/app/nerdle/proc/try_guess(guess as text) as num
	if(completed)
		return FALSE

	if(LAZYLEN(guess) != 5)
		return FALSE

	var/actual_guess = lowertext(guess)

	serialize_guess(actual_guess)
	add_guesses(actual_guess)

	if(actual_guess == target_word)
		pda().audible_message("[pda()] says, \"congratulations! You WON! A real NERDLE™️ Champ!\"")
		play_sfx(pda(), SFX_ARCADE_WIN, ignore_walls = FALSE)
		report_guesses()
		return TRUE

	if(LAZYLEN(guesses) >= max_guesses)
		pda().audible_message("[pda()] says, \"Sorry! You lose! Try again next shift!\"")
		failure = TRUE
		play_sfx(pda(), SFX_ARCADE_LOSE, ignore_walls = FALSE)
		report_guesses()
		return FALSE

	return TRUE

/datum/data/pda/app/nerdle/proc/report_guesses() as null
	SSnerdle.report_winner_or_loser(LAZYLEN(guesses),failure)

/datum/data/pda/app/nerdle/proc/serialize_guess(guess as text) as null
	// We assume that there's 5 letters here, both for the guess and the target word.
	// If we're getting runtimes and someone forwarded "butt" to here I'm going to smite them down.
	var/list/out[5]
	var/list/letter_counts = list() // Track occurrences of each letter in the target word

	// Count count of each letter in the target word
	for(var/i in 1 to 5)
		var/them = target_word[i]
		letter_counts[them] = (letter_counts[them] || 0) + 1

	// First pass: Mark exact matches (NERDLE_YES)
	for(var/i in 1 to 5)
		var/us = guess[i]
		var/them = target_word[i]

		if(us == them)
			out[i] = NERDLE_YES
			letter_counts[them] -= 1 // Reduce the count for this letter

	// Second pass: Mark close matches (NERDLE_CLOSE) and invalid matches (NERDLE_NO)
	for(var/i in 1 to 5)
		if(out[i]) // Skip already marked letters
			continue

		var/us = guess[i]

		if(letter_counts[us] && letter_counts[us] > 0)
			out[i] = NERDLE_CLOSE
			letter_counts[us] -= 1 // Reduce the count for this letter
		else
			out[i] = NERDLE_NO

	add_serialized_guesses(list(out)) // Wrap it in a list so it stays a list

/datum/data/pda/app/nerdle/update_ui(mob/user, list/data /*: list(text = json) */)
	data["guesses"] = (serialized_guesses || list())
	data["guesses_raw"] = (guesses || list())
	data["max"] = max_guesses
	data["used_guesses"] = LAZYLEN(guesses)
	data["target_word"] = target_word //if people fuck around with tgui to cheat at nerdle then I can't really be assed enough to care. we'll know who you are.

/datum/data/pda/app/nerdle/proc/ui_gate(datum/act/op/A) as num
	unnotify()
	return TRUE

CAPABILITIES(/datum/data/pda/app/nerdle)
	op("guess", ui_act("guess", arg("lastword", schema_text(4096))), then(PROC_REF(ui_act_guess)))
/datum/data/pda/app/nerdle/proc/ui_act_guess(datum/act/op/A, lastword as text) as num
	if(!ui_gate(A))
		return FALSE
	. = TRUE
	var/guess = lastword
	var/did_we_guess = try_guess(guess)
	return did_we_guess

#undef NERDLE_YES
#undef NERDLE_NO
#undef NERDLE_CLOSE
