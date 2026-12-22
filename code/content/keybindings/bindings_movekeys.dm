/// A key-up deliberately keeps a brief tap for the next move. Losing
/// input ownership must also discard those pending taps and releases.
/client/proc/reset_movement_keys() as null
	move_keys_held = NONE
	mod_keys_held = NONE
	next_move_dir_add = NONE
	next_move_dir_sub = NONE
	#ifdef CARDINAL_INPUT_ONLY
	last_move_dir_pressed = NONE
	#endif

// These verbs are called for all movemen key press and release events
/client/verb/moveKeyDown(movekeyName as text) as null
	set instant = TRUE
	set hidden = TRUE
	// set name = ".movekeydown"
	set name = "KeyDown"

	// Map text sent by skin.dmf to our numeric codes. (This can be optimized away once we update skin.dmf)
	var/movekey = GLOB.MOVE_KEY_MAPPINGS[movekeyName]

	// Validate input.  Must be one (and only one) of the key codes)
	if(isnull(movekey) || (movekey & ~0xFFF) || (movekey & (movekey - 1)))
		// og_debug("Client [ckey] sent an illegal movement key down: [movekeyName] ([movekey])") // We forward tgui keys nowadays
		return

	// Record that we are now holding the key!
	move_keys_held |= (movekey & 0x0FF)
	mod_keys_held |= (movekey & 0xF00)

	// If we were NOT holding at the start of this move cycle and pressed it, remember that.
	var/movement = MOVEMENT_KEYS_TO_DIR(movekey)
	// An earlier release during cooldown must not mask a fresh tap.
	next_move_dir_sub &= ~movement
	if(movement && !(mod_keys_held & CTRL_KEY)) // TODO-LESHANA - Possibly not holding Alt either
		DEBUG_INPUT("Saving [dirs2text(movement)] into next_move_dir_ADD")
		next_move_dir_add |= movement

	#ifdef CARDINAL_INPUT_ONLY
	if(movement)
		DEBUG_INPUT("set last=[dirs2text(movement)]")
		last_move_dir_pressed = movement
	#endif


/client/verb/moveKeyUp(movekeyName as text) as null
	set instant = TRUE
	set hidden = TRUE
	// set name = ".movekeyup"
	set name = "KeyUp"

	// Map text sent by skin.dmf to our numeric codes. (This can be optimized away once we update skin.dmf)
	var/movekey = GLOB.MOVE_KEY_MAPPINGS[movekeyName]

	// Validate input.  Must be one (and only one) of the key codes)
	if(isnull(movekey) || (movekey & ~0xFFF) || (movekey & (movekey - 1)))
		// log_tgui("Client [ckey] sent an illegal movement key up: [movekeyName] ([movekey])")  // We forward tgui keys nowadays
		return

	// Clear bit indicating we were holding the key
	move_keys_held &= ~movekey
	mod_keys_held &= ~movekey

	// If we were holding at the start of this move cycle and now relased it, remember that.
	var/movement = MOVEMENT_KEYS_TO_DIR(movekey)
	// The matching arrow and WASD key share one direction.
	if(movement && !((next_move_dir_add | MOVEMENT_KEYS_TO_DIR(move_keys_held)) & movement))
		DEBUG_INPUT("Saving [dirs2text(movement)] into next_move_dir_SUB")
		next_move_dir_sub |= movement


// Called every game tick
/client/keyLoop()
	mob.focus?.keyLoop(src)
