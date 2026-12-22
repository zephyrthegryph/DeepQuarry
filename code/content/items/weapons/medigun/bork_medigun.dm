/obj/item/bork_medigun
	name = "prototype bluespace medigun"
	desc = "The Bork BSM-92 or 'Blue Space Medigun' utilizes advanced bluespace technology to transfer beneficial reagents directly to torn tissue. This way, even larger wounds can be mended efficiently in short periods of time"
	icon = 'icons/obj/borkmedigun.dmi'
	icon_state = "medblaster"
	var/wielded_item_state = "medblaster-wielded" as text
	var/base_icon_state = "medblaster" as text
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_medigun.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_medigun.dmi',
		)
	w_class = ITEMSIZE_HUGE
	var/beam_range = 3 as num // How many tiles away it can scan. Changing this also changes the box size.
	var/busy = MEDIGUN_IDLE as num // Set to true when scanning, to stop multiple scans.
	var/action_cancelled = FALSE as num
	var/wielded = FALSE as num
	var/mob/current_target
	canremove = FALSE

/obj/item/bork_medigun/update_twohanding()
	var/mob/living/M = loc
	if(istype(M) && M.item_is_in_hands(src) && !M.hands_are_full())
		wielded = TRUE
		name = "[initial(name)] (wielded)"
	else
		wielded = FALSE
		name = initial(name)
	..()

/obj/item/bork_medigun/update_held_icon()
	if(wielded_item_state)
		var/atom/current_location = loc
		if(istype(current_location, /mob/living))
			var/mob/living/M = current_location
			if(M.can_wield_item(src) && src.is_held_twohanded(M))
				set_item_state_slots_at(slot_l_hand_str, wielded_item_state)
				set_item_state_slots_at(slot_r_hand_str, wielded_item_state)
			else
				set_item_state_slots_at(slot_l_hand_str, initial(item_state))
				set_item_state_slots_at(slot_r_hand_str, initial(item_state))
		..()

// Draws a box showing the limits of movement while scanning something.
// Only the client supplied will see the box.
/obj/item/bork_medigun/proc/draw_box(atom/A, box_size as num, client/C) as /list /*returns: list(/image|null)*/
	var/list/our_box /*: list(/image|null) */ = list()
	// Things moved with pixel_[x|y] will move the box, so this is to correct that.
	var/pixel_x_correction = -A.pixel_x
	var/pixel_y_correction = -A.pixel_y

	var/our_icon_size = world.icon_size
	// First, place the bottom-left corner.
	our_box += draw_line(A, SOUTHWEST, (-box_size * our_icon_size) + pixel_x_correction, (-box_size * our_icon_size) + pixel_y_correction, C)

	var/rendered_size = (box_size * 2) - 1
	// Make a line on the bottom, going right.
	for(var/i = 1 to rendered_size)
		var/x_displacement = (-box_size * our_icon_size) + (our_icon_size * i) + pixel_x_correction
		var/y_displacement = (-box_size * our_icon_size) + pixel_y_correction
		our_box += draw_line(A, SOUTH, x_displacement, y_displacement, C)

	// Bottom-right corner.
	our_box += draw_line(A, SOUTHEAST, (box_size * our_icon_size) + pixel_x_correction, (-box_size * our_icon_size) + pixel_y_correction, C)

	// Second line, for the right side going up.
	for(var/i = 1 to rendered_size)
		var/x_displacement = (box_size * our_icon_size) + pixel_x_correction
		var/y_displacement = (-box_size * our_icon_size) + (our_icon_size * i) + pixel_y_correction
		our_box += draw_line(A, EAST, x_displacement, y_displacement, C)

	// Top-right corner.
	our_box += draw_line(A, NORTHEAST, (box_size * our_icon_size) + pixel_x_correction, (box_size * our_icon_size) + pixel_y_correction, C)

	// Third line, for the top, going right.
	for(var/i = 1 to rendered_size)
		var/x_displacement = (-box_size * our_icon_size) + (our_icon_size * i) + pixel_x_correction
		var/y_displacement = (box_size * our_icon_size) + pixel_y_correction
		our_box += draw_line(A, NORTH, x_displacement, y_displacement, C)

	// Top-left corner.
	our_box += draw_line(A, NORTHWEST, (-box_size * our_icon_size) + pixel_x_correction, (box_size * our_icon_size) + pixel_y_correction, C)

	// Fourth and last line, for the left side going up.
	for(var/i = 1 to rendered_size)
		var/x_displacement = (-box_size * our_icon_size) + pixel_x_correction
		var/y_displacement = (-box_size * our_icon_size) + (our_icon_size * i) + pixel_y_correction
		our_box += draw_line(A, WEST, x_displacement, y_displacement, C)
	return our_box

// Draws an individual segment of the box.
/obj/item/bork_medigun/proc/draw_line(atom/A, line_dir as num, line_pixel_x as num, line_pixel_y as num, client/C) as /image
	var/image/line = image(icon = 'icons/effects/effects.dmi', loc = A, icon_state = "stripes", dir = line_dir)
	line.pixel_x = line_pixel_x
	line.pixel_y = line_pixel_y
	line.plane = PLANE_FULLSCREEN // It's technically a HUD element but it doesn't need to show above item slots.
	line.appearance_flags = RESET_TRANSFORM|RESET_COLOR|RESET_ALPHA|NO_CLIENT_COLOR|TILE_BOUND
	line.alpha = 125
	C.images += line
	return line

// Removes the box that was generated before from the client.
/obj/item/bork_medigun/proc/delete_box(list/box_segments /*: list(/image|null) */, client/C) as null
	for(var/i in box_segments)
		C.images -= i
		spent(i)

/obj/item/bork_medigun/proc/color_box(list/box_segments /*: list(/image|null) */, new_color as text, new_time as num) as null
	for(var/i in box_segments)
		animate(i, color = new_color, time = new_time)

CAPABILITIES(/obj/item/bork_medigun)
	configure(item_combat(force = 0))
	op("interaction_hand", hand(), then(PROC_REF(interaction_hand)))
	ref_one(nameof(current_target), /mob)

/// Old attack_hand.
/obj/item/bork_medigun/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.get_inactive_hand() == src)// && loc != get_turf)
		return TRUE
	return OP_DECLINE

/// Relation view: current target (reads null once it is gone).
/obj/item/bork_medigun/proc/current_target() as /mob
	return current_target
