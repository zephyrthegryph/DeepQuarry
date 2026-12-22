/*
	Alternate Appearances! By RemieRichards
	A framework for replacing an atom (and it's overlays) with an override = 1 image, that's less shit!

	alternate_appearances and viewing_alternate_appearances vars previously
	on /atom are now the lazy alt_appearances_owned and
	alt_appearances_viewing vars (code/datums/sparse_vars/alt_appearance.dm).
	Helpers (get_alt_appearances, etc.) are global procs so we don't bloat
	/atom's proc-table with new instance methods.
*/

/datum/alternate_appearance
	var/key = "" as text
	var/image/img
	/// The mobs shown this appearance: a relation list (partner: atom.alt_appearances_viewing).
	var/list/mob/viewers
	/// The atom owning us (atom.alt_appearances_owned[key]): a one-sided back view.
	var/tmp/atom/owner

/datum/alternate_appearance/proc/display_to(list/displayTo /*: list(/mob) */) as null
	if(!displayTo || !displayTo.len)
		return
	for(var/mob/M as anything in displayTo)
		rel_add(src, nameof(viewers), M) // lists us in M.alt_appearances_viewing too
		if(M.client)
			client_images_include(M.client, img)

/datum/alternate_appearance/proc/hide(list/hideFrom /*: list(/mob) */) as null
	var/list/hiding = hideFrom || viewers?.Copy()

	for(var/mob/M as anything in hiding)
		if(M.client)
			client_images_remove(M.client, img)
		rel_remove(src, nameof(viewers), M) // and from M.alt_appearances_viewing

/datum/alternate_appearance/proc/remove() as null
	hide()

// its image comes off everyone who saw it; phase 2 takes it out of its owner's list and phase 4
// drops the viewing links.
/datum/alternate_appearance/on_destroy(force as num)
	remove()
	..()

/atom/proc/add_alt_appearance(key as text, image/img, list/displayTo /*: list(/mob) */ = list()) as null
	if(!key || !img)
		return
	var/datum/alternate_appearance/AA = new()
	AA.img = img
	AA.set_key(key)
	rel_set(AA, nameof(AA.owner), src)

	rel_add(src, nameof(alt_appearances_owned), AA, key) // deletes the one it replaces
	if(displayTo && displayTo.len)
		display_alt_appearance(key, displayTo)

/atom/proc/remove_alt_appearance(key as text) as null
	var/list/owned /*: list(text = /datum/alternate_appearance) */ = get_alt_appearances(src)
	if(owned && owned[key])
		rel_add(src, nameof(alt_appearances_owned), null, key)

/atom/proc/remove_all_alt_appearances() as null
	rel_clear(src, nameof(alt_appearances_owned))

/atom/proc/display_alt_appearance(key as text, list/displayTo /*: list(/mob) */) as null
	var/list/owned /*: list(text = /datum/alternate_appearance) */ = get_alt_appearances(src)
	if(!owned || !key)
		return
	var/datum/alternate_appearance/AA = owned[key]
	if(!AA || !AA.img)
		return
	AA.display_to(displayTo)

/atom/proc/hide_alt_appearance(key as text, list/hideFrom /*: list(/mob) */) as null
	var/list/owned /*: list(text = /datum/alternate_appearance) */ = get_alt_appearances(src)
	if(!owned || !key)
		return
	var/datum/alternate_appearance/AA = owned[key]
	if(!AA)
		return
	AA.hide(hideFrom)


/// The atom owning this appearance.
/datum/alternate_appearance/proc/owner() as /atom
	return owner
