/*
 * True autofire (hold-to-fire).
 *
 * A gun with `automatic = 1` sustains fire while the left mouse button is held
 * over a target: the existing Fire() path is re-pulled at the gun's fire_delay
 * cadence until the button is released, the target is lost, the gun leaves the
 * active hand, the user dies, or the gun runs dry.
 *
 * Design notes:
 *   - This drives the *existing* fire path; it adds no new shooting logic.  Each
 *     trigger pull respects the gun's current firemode (a 3-round-burst gun
 *     fires repeated bursts; a semi-auto-only gun fires repeated single shots).
 *   - Cadence is gated on gun.next_fire_time, which Fire()/handle_gunfire already
 *     set correctly for both single shots and bursts, so the loop needs no
 *     knowledge of burst internals.
 *   - The loop is timer-driven (no long-lived sleeping proc) so it is cheap and
 *     trivially cancellable.
 *   - Mouse capture is at /client level so it works over turfs, objs and mobs.
 *     HUD (screen) clicks and non-left buttons are ignored; ..() is always
 *     called so normal clicking, examine, drag-drop etc. are untouched.
 *   - Empty guns stop the loop via /obj/item/gun/handle_click_empty (see gun.dm),
 *     so a dry magazine yields a single click rather than a stream.
 */

// ---------------------------------------------------------------------------
// Per-mob autofire state + loop
// ---------------------------------------------------------------------------

/// TRUE while a hold-to-fire session runs (the mob holds it on itself): autofire_tick() repeats every autofire_delay (its every() in CAPABILITIES(/mob/living)).
STAT(/mob/living, autofire_on, ANY)

/// The every() interval of autofire_tick(): the wait the last tick set.
/mob/living/proc/autofire_interval(datum/act/A) as num
	return STATE_GET(src, autofire, autofire_delay)

/// Begin (or retarget) a held-trigger autofire session with gun G at target.
/mob/living/proc/start_autofire(obj/item/gun/G, atom/target, params as text) as null
	if(QDELETED(G) || QDELETED(target))
		return
	link_make(src, LK_AUTOFIRE_GUN, G)
	STATE_REF_SET(src, autofire, autofire_target, target)
	STATE_SET(src, autofire, autofire_params, params)
	if(!autofire_on)
		STATE_SET(src, autofire, autofire_delay, 0) // the first trigger pull comes right away
		hold(src, STAT_AUTOFIRE_ON, null, src)

/// Update the target/params of an in-progress session (mouse dragged onto a new
/// tile while the button is still held).  No-op if not autofiring.
/mob/living/proc/update_autofire_target(atom/target, params as text) as null
	if(autofire_on && !QDELETED(target))
		STATE_REF_SET(src, autofire, autofire_target, target)
		STATE_SET(src, autofire, autofire_params, params)

/// End any autofire session and clear all held state.  Safe to call when idle.
/mob/living/proc/stop_autofire() as null
	release(src, STAT_AUTOFIRE_ON, src)
	link_break(src, LK_AUTOFIRE_GUN)
	STATE_REF_SET(src, autofire, autofire_target, null)
	STATE_SET(src, autofire, autofire_params, null)

/// One iteration of the hold-to-fire loop (declared: while autofire_on).  Fires if the gun is
/// ready and sets the wait before the next one; a stop condition ends the session.
/mob/living/proc/autofire_tick(datum/act/A) as null
	var/obj/item/gun/G = autofire_gun()
	var/atom/target = autofire_target()
	// Stop conditions: gun gone / not in hand / no longer automatic / KO'd or
	// dead / target gone.
	if(QDELETED(src) || stat || QDELETED(G) || !G.automatic \
			|| get_active_hand() != G || QDELETED(target))
		stop_autofire()
		return

	var/delay
	if(COOLDOWN_FINISHED(G, next_fire_time))
		G.Fire(target, src, STATE_GET(src, autofire, autofire_params))
		// Re-check: Fire()/handle_click_empty may have ended the session
		// (dropped gun, ran dry) this tick.
		if(!autofire_on)
			return
		delay = max(1, G.fire_delay)
	else
		// Not ready yet (mid-burst or cooling down): wait exactly until it is.
		delay = max(1, G.next_fire_time - world.time)

	STATE_SET(src, autofire, autofire_delay, delay)

// ---------------------------------------------------------------------------
// Client mouse capture
// ---------------------------------------------------------------------------

/// TRUE if this mouse event is a plain left-click on the game map (not a HUD
/// screen object, not a right/middle click).
/client/proc/autofire_is_map_left_click(atom/object, params as text) as num
	if(istype(object, /atom/movable/screen))	// HUD element, not the world
		return FALSE
	if(!isatom(object))
		return FALSE
	var/list/pa /*: list(text = text) */ = params2list(params)
	if(GLOB.input_router.click_is(pa, TYPE_TABLE_GET(GLOB.input_router, secondary_table), INPUT_ACTION_ALTERNATE_SECONDARY) || GLOB.input_router.click_is(pa, TYPE_TABLE_GET(GLOB.input_router, click_catcher_table), INPUT_ACTION_SWAP_HANDS))
		return FALSE
	return TRUE

/// The client's mouse as this mob (code/engine/kernel/entry.dm): a right click while a cell grid piece is dragged turns it; a press on the map with a gun that fires automatically starts the burst, a release
/// stops it, and a drag with the button down sweeps the fire onto whatever the cursor is over (a point on the map, not a HUD element).
/mob/living/input_client_mouse(kind as text, atom/target, atom/over, params as text)
	cell_grid_drag_mouse(src, kind, params) // a right click turns a dragged cell grid piece; the release ends its drag
	switch(kind)
		if(INPUT_MOUSE_DOWN)
			if(!client?.autofire_is_map_left_click(target, params))
				return
			var/obj/item/held_item = get_active_hand()
			if(istype(held_item, /obj/item/gun))
				var/obj/item/gun/G = held_item
				if(G.automatic)
					start_autofire(G, target, params)
		if(INPUT_MOUSE_UP)
			stop_autofire()
		if(INPUT_MOUSE_DRAG)
			if(!autofire_on)
				return
			if(isatom(over) && !istype(over, /atom/movable/screen))
				update_autofire_target(over, params)

/// the gun the mob is firing while its trigger is held: a sparse link (LK_AUTOFIRE_GUN), null once the gun is deleted.
/mob/living/proc/autofire_gun() as /obj/item/gun
	return link_get(src, LK_AUTOFIRE_GUN)

/// the atom the mob is firing at: a weak lazy state field, null once it is deleted.
/mob/living/proc/autofire_target() as /atom
	return STATE_REF(src, autofire, autofire_target)
