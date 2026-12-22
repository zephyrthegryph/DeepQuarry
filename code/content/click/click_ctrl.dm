/// Pull (default: ctrl click): the target's click_ctrl, else pull it.
/mob/proc/action_pull(atom/A) as null
	base_click_ctrl(A)

/**
 * ### Base proc for ctrl click interaction left click.
 *
 * If you wish to add custom `click_ctrl` behavior for a single type, use that proc.
 */
/mob/proc/base_click_ctrl(atom/target) as num
	SHOULD_NOT_OVERRIDE(TRUE)

	// Check if they've hooked in to prevent src from ctrl clicking anything

	// If it has a signal handler that returns a click action, done.

	// If it has a custom click_alt that returns success/block, done.
	return target.click_ctrl(src) & CLICK_ACTION_ANY
	/* //NYI
	if(can_perform_action(target, target.interaction_flags_click | SILENT_ADJACENCY))
		return target.click_ctrl(src) & CLICK_ACTION_ANY
	return
	*/ //NYI END

/**
 * Ctrl click
 * For most objects, pull
 */
/mob/living/base_click_ctrl(atom/target)
	SHOULD_NOT_OVERRIDE(TRUE)

	. = ..()
	if(. || COOLDOWN_TIMELEFT(cooldowns_view(src), next_move)) // || !can_perform_action(target, NOT_INSIDE_TARGET | SILENT_ADJACENCY | ALLOW_RESTING | FORBID_TELEKINESIS_REACH))
		return

	. = TRUE
	if(ismovable(target))
		pull_target(target)

/// Tag (default: ctrl + middle click): admins tag the datum; others Pull.
/mob/proc/action_tag(atom/A) as null
	if(check_rights_for(client, R_ADMIN))
		client.toggle_tag_datum(A)
		return
	action_pull(A)

/**
 * ## Custom ctrl click interaction
 * Override this to change default ctrl click behavior. Return `CLICK_ACTION_SUCCESS`, `CLICK_ACTION_BLOCKING` or `NONE`.
 *
 * ### Guard clauses
 * Consider adding `interaction_flags_click` before adding unique guard clauses.
 *
 * ### Return flags
 * Forgetting your return will cause the default ctrl click behavior to occur thereafter.
 *
 * Returning any value besides NONE will stop the attack chain and thus stop the object from getting pulled/grabbed
 **/
/atom/proc/click_ctrl(mob/user) as num
	SHOULD_CALL_PARENT(FALSE)
	return NONE

/turf/click_ctrl(mob/user)
	user.stop_pulling()

/// Quick (default: ctrl + shift click): the target's click_ctrl_shift.
/mob/proc/action_quick(atom/A) as null
	base_click_ctrl_shift(A)

/**
 * ### Base proc for ctrl shift click interaction left click.
 *
 * If you wish to add custom `click_ctrl_shift` behavior for a single type, use that proc.
 */
/mob/proc/base_click_ctrl_shift(atom/target) as null
	SHOULD_NOT_OVERRIDE(TRUE)

	// Check if they've hooked in to prevent src from ctrl clicking anything

	// If it has a signal handler that returns a click action, done.

	target.click_ctrl_shift(src)
	/* //NYI
	// Proceed with ctrl shift click
	if(can_perform_action(target, target.interaction_flags_click | SILENT_ADJACENCY))
		target.click_ctrl_shift(src)
	*/

/**
 * ## Custom ctrl shift click interaction
 *
 * ### Guard clauses
 * Consider adding `interaction_flags_click` before adding unique guard clauses.
 **/
/atom/proc/click_ctrl_shift(mob/user) as num
	SHOULD_CALL_PARENT(FALSE)
	return NONE
