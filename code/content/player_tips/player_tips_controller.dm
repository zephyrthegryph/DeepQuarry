/*Main file that controls frequency of OOC player tips
Whether player tips start firing at all is determined by a global preference
Weighted list of player tips held in a separate file.
Controlled by the player_tips subsystem under code/controllers/subsystems/player_tips

*/

/datum/player_tips
	var/min_tip_delay = 45 MINUTES as num
	var/max_tip_delay = 75 MINUTES as num
	var/tip_delay = 5 MINUTES as num //10 minute initial delay for first tip of the day. Timer starts 5 minutes after game starts, plus 5 minutes here. Gets overwritten afterwards
	COOLDOWN_DECLARE(tip_cooldown)
	var/last_tip = null as text|null
	var/list/HasReceived /* Tracking who received tips. We let them know how to turn them off if they're not on this list. Stores CKeys until round-end. */ //: list(text)

//Called every 5 minutes as defined in the subsystem.
/datum/player_tips/proc/check_next_tip() as num
	if(!COOLDOWN_FINISHED(src, tip_cooldown))
		return FALSE

	COOLDOWN_START(src, tip_cooldown, tip_delay)
	tip_delay = rand(min_tip_delay, max_tip_delay)
	return TRUE

/datum/player_tips/proc/set_current_tip() as null
	var/tip = pick_tip("none") //"none" picks a random topic of advice.
	var/stopWhile = 0
	while(tip == last_tip) //Prevent posting the same tip twice in a row if possible, but don't force it.
		tip = pick_tip("none")
		stopWhile = stopWhile + 1
		if(stopWhile >= 10)
			break
	last_tip = tip

/datum/player_tips/proc/send_tip(mob/target_mob) as null
	if(target_mob.key && !(target_mob.key in HasReceived))
		to_chat(target_mob, span_warning("You have periodic player tips enabled. You may turn them off at any time with the Toggle Receiving Player Tips verb in Preferences, or in character set up under the OOC tab!\nPlayer tips appear every 45-75 minutes."))
		LAZYADD(HasReceived, target_mob.key)
	to_chat(target_mob, span_notice("[GLOB.is_valid_url.Replace(last_tip, span_linkify("$1"))]"))
