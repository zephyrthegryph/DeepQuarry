// The vis overlay cache system's API (code/datums/vis_overlay_service.dm declares the system).
//
//   SSvis_overlays.add_vis_overlay(thing, icon, iconstate, layer, plane, dir, alpha, add_appearance_flags, add_vis_flags, unique)
//   SSvis_overlays.remove_vis_overlay(thing, overlays)
//
// Atoms use /atom/proc/add_vis_overlay() and remove_vis_overlay(), which call these.

//the "thing" var can be anything with vis_contents which includes images - in the future someone should totally allow vis overlays to be passed in as an arg instead of all this bullshit
/datum/system/vis_overlays/proc/add_vis_overlay(atom/movable/thing, icon /*: /icon|text */, iconstate as text, layer as num, plane as num, dir as num, alpha = 255 as num, add_appearance_flags = NONE as num, add_vis_flags = NONE as num, unique = FALSE as num) /*returns: text|/obj/effect/overlay/vis*/
	var/obj/effect/overlay/vis/overlay
	if(!unique)
		. = "[icon]|[iconstate]|[layer]|[plane]|[dir]|[alpha]|[add_appearance_flags]"
		overlay = vis_overlay_cache[.]
		if(!overlay)
			overlay = _create_new_vis_overlay(icon, iconstate, layer, plane, dir, alpha, add_appearance_flags, add_vis_flags)
			rel_add(src, nameof(vis_overlay_cache), overlay, .)
		else
			overlay.unused = 0
	else
		overlay = _create_new_vis_overlay(icon, iconstate, layer, plane, dir, alpha, add_appearance_flags, add_vis_flags)
		overlay.cache_expiration = -1
		var/cache_id = "[handle_text(handle_of(overlay))]@{[world.time]}"
		rel_add(src, nameof(vis_overlay_cache), overlay, cache_id)
		. = overlay
	vis_add(thing, overlay)

	if(!isatom(thing))
		return overlay

	rel_add(thing, nameof(thing.managed_vis_overlays), overlay)
	return overlay

/datum/system/vis_overlays/proc/remove_vis_overlay(atom/movable/thing, list/overlays) as null
	vis_remove(thing, overlays)
	if(!isatom(thing))
		return
	// `overlays` may be a single overlay, or a list (even thing.managed_vis_overlays itself).
	var/list/removing = islist(overlays) ? overlays.Copy() : list(overlays)
	for(var/obj/effect/overlay/vis/overlay as anything in removing)
		rel_remove(thing, nameof(thing.managed_vis_overlays), overlay)
