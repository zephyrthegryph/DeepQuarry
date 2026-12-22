/datum/game_mode/var/next_spawn = 0 as num
/datum/game_mode/var/min_autotraitor_delay = 4200 as num  // Approx 7 minutes.
/datum/game_mode/var/max_autotraitor_delay = 12000 as num // Approx 20 minutes.
/datum/game_mode/var/process_count = 0 as num
/// The round is playing: the mode's every() (mode_step) runs while this holds. SSticker sets it at round start and clears it when the round ends.
/datum/game_mode/var/mode_running = FALSE as num

/datum/game_mode/proc/get_usable_templates(list/supplied_templates /*: list(/datum/antagonist) */) as /list /*returns: list(/datum/antagonist)*/
	var/list/usable_templates /*: list(/datum/antagonist) */ = list()
	for(var/datum/antagonist/A in supplied_templates)
		if(A.can_late_spawn())
			message_admins("[uppertext(name)]: [A.id] selected for spawn attempt.")
			usable_templates |= A
	return usable_templates

/// every(): the mode's periodic work every 2 s while mode_running (the round plays).
/datum/game_mode/proc/mode_step(datum/act/timer/A) as null
	// Slow this down a bit so latejoiners have a chance of being antags.
	process_count++
	if(process_count >= 10)
		process_count = 0
		try_latespawn()

/datum/game_mode/proc/latespawn(mob/living/carbon/human/character) as num
	if(!character.mind)
		return
	try_latespawn(character.mind)
	return 0

/datum/game_mode/proc/try_latespawn(datum/mind/player, latejoin_only) as null

	if(emergency_shuttle_departed() || !round_autoantag)
		return

	if(SSemergency_shuttle.is_moving_or_warming_up())
		return // Don't do anything if the shuttle's coming.

	var/mills = round_duration_in_ds
	var/mins = round((mills % 36000) / 600)
	var/hours = round(mills / 36000)

	if(hours >= 2 && mins >= 40) // Don't do anything in the last twenty minutes of the round, as well.
		return

	if(!COOLDOWN_FINISHED(src, next_spawn))
		return

	message_admins("[uppertext(name)]: Attempting spawn.")

	var/list/usable_templates /*: list(/datum/antagonist) */
	if(latejoin_only && length(latejoin_templates))
		usable_templates = get_usable_templates(latejoin_templates)
	else if (antag_templates && antag_templates.len)
		usable_templates = get_usable_templates(antag_templates)
	else
		message_admins("[uppertext(name)]: Failed to find configured mode spawn templates, please disable auto-antagonists until one is added.")
		set_round_autoantag(0)
		return

	while(usable_templates.len)
		var/datum/antagonist/spawn_antag = pick(usable_templates)
		usable_templates -= spawn_antag
		if(spawn_antag.attempt_late_spawn(player))
			message_admins("[uppertext(name)]: Attempting to latespawn [spawn_antag.id]. ([spawn_antag.get_antag_count()]/[spawn_antag.cur_max])")
			COOLDOWN_START(src, next_spawn, rand(min_autotraitor_delay, max_autotraitor_delay))
			return
	message_admins("[uppertext(name)]: Failed to proc a viable spawn template.")
	COOLDOWN_START(src, next_spawn, rand(min_autotraitor_delay, max_autotraitor_delay))
