/// The screentip for `target`: what Click, Alt-click and Alt + right click would do to it (the op engine's screentip_for()), under its name.
/// Null when no op answers any of them: a bare name is not a screentip, so nothing is shown.
/proc/interaction_screentip_text(mob/user, atom/target, obj/item/held) as text
	if(!user || !target)
		return null
	var/list/parts /*: list(null|text) */ = list()
	for(var/gesture in list(GESTURE_CLICK, GESTURE_ALT, GESTURE_ALT_RIGHT))
		var/line = screentip_for(user, target, held, gesture)
		if(line)
			parts += line
	if(!length(parts))
		return null
	return "[capitalize(target.name)]\n[jointext(parts, "\n")]"

// ---------------------------------------------------------------------------
// Screentips: one screen object per client, updated when the hovered atom or
// the held item changes.

/atom/movable/screen/interaction_screentip
	name = ""
	icon = null
	icon_state = null
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	screen_loc = "TOP,LEFT"
	plane = PLANE_PLAYER_HUD_ABOVE
	maptext_height = 64
	maptext_width = 480
	maptext_x = 0
	maptext_y = -48

/// This client's screentip, when screentips are on.
/client/var/tmp/atom/movable/screen/interaction_screentip/screentip
/// What the screentip was made from, so it only updates when the hovered atom or the held item changes.
/client/var/tmp/screentip_key as text|null

/// Are screentips on for this client?
/client/proc/screentips_enabled() as num
	return prefs?.read_preference(/datum/preference/toggle/screentips) ? TRUE : FALSE

/// Refreshes the screentip for the hovered atom. Cheap when nothing changed.
/client/proc/update_screentip() as null
	if(!screentips_enabled() || !mob)
		clear_screentip()
		return
	var/atom/hovered = hovered_atom()
	var/obj/item/held = mob.get_active_hand()
	var/key = "[hovered ? REF(hovered) : "none"]|[held ? REF(held) : "none"]"
	if(key == screentip_key && screentip && (screentip in screen))
		return
	screentip_key = key
	var/text = hovered ? interaction_screentip_text(mob, hovered, held) : null
	if(!screentip)
		rel_set(src, nameof(screentip), new /atom/movable/screen/interaction_screentip)
	if(!(screentip in screen))
		screen += screentip
	screentip.maptext = text ? MAPTEXT("<span style='text-align:center'>[replacetext(html_encode(text), "\n", "<br>")]</span>") : null

/client/proc/clear_screentip() as null
	screentip_key = null
	if(screentip)
		screen -= screentip
		screentip.maptext = null

