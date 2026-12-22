/// A movable's generic emissive blocker is a copy of its sprite taken at init (/atom/movable/Initialize()). When a look
/// changes the sprite, the copy follows it, so the blocker keeps the shape of what is drawn rather than of the state the
/// type started in.
/proc/look_resync_emissive_blocker(atom/movable/AM, old_icon /*: /icon */, old_state as text) as null
	if(motion_of(AM).blocks_emissive != EMISSIVE_BLOCK_GENERIC || !AM.priority_overlays)
		return
	var/list/entries /*: list(/image|/mutable_appearance|list(/image|/mutable_appearance)|null) */ = islist(AM.priority_overlays) ? AM.priority_overlays : list(AM.priority_overlays)
	// The shared blocker is an immutable appearance. A typed loop skips it.
	for(var/mutable_appearance/old as anything in entries)
		if(old.plane != PLANE_EMISSIVE || old.icon != old_icon || old.icon_state != old_state)
			continue
		var/mutable_appearance/blocker = mutable_appearance(AM.icon, AM.icon_state, plane = PLANE_EMISSIVE, alpha = AM.alpha)
		blocker.color = GLOB.em_block_color
		blocker.appearance_flags |= AM.appearance_flags
		look_replace_priority_overlay(AM, old, blocker)
		return

/atom/movable/look_changed_sprite(old_icon /*: /icon */, old_state as text)
	look_resync_emissive_blocker(src, old_icon, old_state)

/// The hands draw this item with its item_state. Whoever holds or wears it watches its look (look.watch_look()), so the new state is shown
/// there when this look is applied; nothing to call.
/obj/item/look_apply_held_state(state as text)
	if(item_state != state)
		set_item_state(state)

/atom/look_apply_light(range as num, power, color /*: text|list(num) */)
	set_glow(src, GLOW(range, power, color))

/atom/look_remove_filter(name as text)
	remove_filter(name)

/atom/look_add_filter(name as text, priority as num, list/params /*: list(text = num|text|list(num)|/icon|/file) */)
	add_filter(name, priority, params)
