//KEEP THE STREAK ALIVE
SYSTEM_DEF(nerdle)
	name = "nerdle"
	init_stage = INITSTAGE_MAIN
	var/target_word = "fuckd" as text

	var/list/player_attempts = list(0,0,0,0,0,0,0) /* serialized, index = count of people who win/lose with that many guesses, 7 is for all the losers */ //: list(text = num)
	var/total_players = 0 as num

/datum/system/nerdle/initialize()
	var/list/l /*: list(text) */ = world.file2list("strings/nerdle_dict.txt")
	target_word = text_or_null(pick(l))
	l = null

/datum/system/nerdle/proc/report_winner_or_loser(guesses as num, failure = FALSE as num) as null
	guesses = clamp(guesses,1,7)
	if(failure)
		guesses = 7 //fail

	player_attempts[guesses] = player_attempts[guesses]+1
	total_players ++

/datum/system/nerdle/can_vv_get(var_name as text) //the sancity of nerdle shall not be infringed by man or any of the gods above them.
	if(var_name == NAMEOF(src, target_word))
		return FALSE
	return ..()
