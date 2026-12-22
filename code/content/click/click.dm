/*
	Click code cleanup
	~Sayu
*/

// 1 decisecond click delay (above and beyond mob/next_move)

// /atom/Click, DblClick, MouseWheel, MouseDrop and /mob/proc/ClickOn live with the
// input router (code/modules/keybindings/router.dm); per-actor click handling is in
// the capability adapters (code/modules/keybindings/adapters.dm).

/mob/proc/setClickCooldown(timeout as num) as null
	STATE_SET(src, cooldowns, next_click, world.time + (max(timeout, COOLDOWN_TIMELEFT(cooldowns_view(src), next_click))))

/mob/proc/checkClickCooldown() as num
	if(COOLDOWN_TIMELEFT(cooldowns_view(src), next_click) && !CONFIG_GET(flag/no_click_cooldown))
		return FALSE
	return TRUE

// Default behavior: ignore double clicks, the second click that makes the doubleclick call already calls for a normal click
/mob/proc/DblClickOn(atom/A, params as text) as null
	return

/*
	Translates into attack_hand, etc.

	Note: proximity_flag here is used to distinguish between normal usage (flag=1),
	and usage when clicking on things telekinetically (flag=0).  This proc will
	not be called at ranged except with telekinesis.

	proximity_flag is not currently passed to attack_hand, and is instead used
	in human click code to allow glove touches only at melee range.
*/
/// `stance` is the input's stance (the adapter reads it once: input_stance()).
/mob/proc/UnarmedAttack(atom/A, proximity_flag as num, stance = I_HURT as text) as num
	return

/mob/living/UnarmedAttack(atom/A, proximity_flag as num, stance = I_HURT as text)

	if(is_incorporeal())
		return 0

	if(!SSticker)
		to_chat(src, "You cannot attack people before the game has started.")
		return 0

	if(stat)
		return 0

	// prevent picking up items while being in them
	if(istype(A, /obj/item) && A == loc)
		return 0

	return 1

/*
	Ranged unarmed attack:

	This currently is just a default for all mobs, involving
	laser eyes and telekinesis.  You could easily add exceptions
	for things like ranged glove touches, spitting alien acid/neurotoxin,
	animals lunging, etc.
*/
/// `stance` is the input's stance (the adapter reads it once: input_stance()).
/mob/proc/RangedAttack(atom/A, params as text, stance = I_HURT as text) as null
	if(!mutation_count()) return
	if((has_mutation(LASER_EYES)) && stance == I_HURT)
		LaserEyes(A) // moved into a proc below
	else if(has_telegrip())
		var/datum/input_adapter/telekinesis/telekinesis = INPUT_ADAPTER(telekinesis)
		telekinesis.use(src, A, null, params)
/*
	Restrained ClickOn

	Used when you are handcuffed and click things.
	Not currently used by anything but could easily be.
*/
/mob/proc/RestrainedClickOn(atom/A, stance = I_HURT as text) as null
	return

/*
	Action procs. The input router turns a click into an abstract action
	(code/__defines/input_actions.dm) and runs the mob proc named after it
	(/datum/input_adapter/proc/handler_for); which keys produce which action is
	the click tables' business, never these procs'. Mob types override an action
	proc to change what the action does for them (AI, cyborgs, hardsuits).
*/

/// Swap hands (default: middle click).
/mob/proc/action_swap_hands(atom/A) as null
	swap_hand()

/// Inspect (default: shift click): examine, through the target's inspected_by().
/mob/proc/action_inspect(atom/A) as null
	A.inspected_by(src)

/// What a target does when inspected. Override for a custom Inspect.
/atom/proc/inspected_by(mob/user) as null
	if(user.client && !user.is_remote_viewing())
		user.examinate(src)
	return

/mob/proc/TurfAdjacent(turf/tile) as num
	return tile.Adjacent(src)

/// Point (default: shift + middle click).
/mob/proc/action_point(atom/A) as null
	pointed(A)

/*
	Misc helpers

	Laser Eyes: as the name implies, handles this since nothing else does currently
	face_atom: turns the mob towards what you clicked on
*/
/mob/proc/LaserEyes(atom/A, params as text) as null
	return

/mob/living/LaserEyes(atom/A, params as text)
	setClickCooldown(4)
	var/turf/T = get_turf(src)

	var/obj/item/projectile/beam/laser_vision/LE = new (T)
	LE.set_icon('icons/effects/genetics.dmi')
	LE.set_icon_state("eyelasers")
	play_sfx(src, SFX_WEAPONS_TASER2)
	rel_set(LE, nameof(LE.firer), src)
	LE.preparePixelProjectile(A, src, params)
	LE.fire()

/mob/living/carbon/human/LaserEyes(atom/A, params as text)
	if(nutrition_of(src)>0)
		..()
		set_nutrition(max(nutrition_of(src) - rand(1,5),0))
	else
		to_chat(src, span_warning("You're out of energy!  You need food!"))

// Simple helper to face what you clicked on, in case it should be needed in more than one place
/mob/proc/face_atom(atom/atom_to_face) as null
	if(src?.buckled_to() || stat != CONSCIOUS || !atom_to_face || !x || !y || !atom_to_face.x || !atom_to_face.y)
		return
	var/dx = atom_to_face.x - x
	var/dy = atom_to_face.y - y
	if(!dx && !dy) // Wall items are graphically shifted but on the floor
		if(atom_to_face.pixel_y > 16)
			set_dir(NORTH)
		else if(atom_to_face.pixel_y < -16)
			set_dir(SOUTH)
		else if(atom_to_face.pixel_x > 16)
			set_dir(EAST)
		else if(atom_to_face.pixel_x < -16)
			set_dir(WEST)
		return

	if(abs(dx) < abs(dy))
		if(dy > 0)
			set_dir(NORTH)
		else
			set_dir(SOUTH)
	else
		if(dx > 0)
			set_dir(EAST)
		else
			set_dir(WEST)

/atom/movable/screen/click_catcher
	name = "" // Empty string names don't show up in context menu clicks
	icon = 'icons/mob/screen_gen.dmi'
	icon_state = "click_catcher"
	plane = CLICKCATCHER_PLANE
	layer = LAYER_HUD_UNDER
	mouse_opacity = 2
	screen_loc = "SOUTHWEST to NORTHEAST"

CAPABILITIES(/atom/movable/screen/click_catcher)
	click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm). The turf a catcher click resolves to gets
/// the click (its own native Click, still inside this one).
/atom/movable/screen/click_catcher/proc/click_input(datum/act/input/A) as num
	var/result = resolve_click_with_actor(A.actor, A.params)
	if(isturf(result))
		var/turf/T = result
		T.Click(A.native["location"], A.native["control"], A.params)
	return TRUE

/atom/movable/screen/click_catcher/proc/resolve_click_with_actor(mob/user, params as text) /*returns: num|/turf*/
	var/list/P /*: list(text = text) */ = params2list(params)
	switch(GLOB.input_router.classify(P, TYPE_TABLE_GET(GLOB.input_router, click_catcher_table)))
		if(INPUT_ACTION_SWAP_HANDS)
			if(istype(user, /mob/living/carbon))
				var/mob/living/carbon/C = user
				C.swap_hand()
				return 1
	var/turf/T = get_turf(user)
	if(T)
		T = screen_loc2turf(P[SCREEN_LOC], T)
		if(T)
			if(GLOB.input_router.classify(P, TYPE_TABLE_GET(GLOB.input_router, shift_table)) == INPUT_ACTION_INSPECT)
				user.face_atom(T)
				return 1
			return T
	return 1

/// MouseWheelOn
/mob/proc/MouseWheelOn(atom/A, delta_x as num, delta_y as num, params as text) as null

/mob/proc/check_click_intercept(params as text,A /*: /atom */) as num
	//Client level intercept
	if(client?.click_intercept())
		if(call(client.click_intercept(), "InterceptClickOn")(src, params, A))
			return TRUE

	return FALSE
