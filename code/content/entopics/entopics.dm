//Augmented reality objects and their associated systems for attaching to things
/datum/entopic
	var/name //: text|null
	var/suffix //: text|null
	var/icon //: /file|/icon|null
	var/icon_state //: text|null
	var/plane //: num|null
	var/layer //: num|null
	/// Weak handle of the atom it is attached to (read it with holder()); the entopic does not keep its holder alive.
	var/holder //: /datum|null
	var/alpha = 200 as num //Holo-ish
	var/override = FALSE as num

	var/image/my_image
	var/registered = FALSE as num // Less expensive to make it a finite state than to use |= on entopic_images or anything like that.

/datum/entopic/New(atom/aholder, icon/aicon, aicon_state as text, aalpha as num, aplane as num, alayer as num, aoverride as num, aname as text, asuffix as text)
	ASSERT(aholder && (isicon(aicon) || isicon(icon)))

	//Everything we need to set in the initializer
	var/image/tempimage = image(icon = aicon || icon, loc = aholder, icon_state = aicon_state || icon_state)

	//And everything we don't (order of prescidence: directly passed, datum-specified, then natural byond)
	if(aplane)
		tempimage.plane = plane = aplane
	else if(plane)
		tempimage.plane = plane

	if(alayer)
		tempimage.layer = layer = alayer
	else if(layer)
		tempimage.layer = layer

	if(aalpha)
		tempimage.alpha = alpha = aalpha
	else if(alpha)
		tempimage.alpha = alpha

	if(aoverride)
		tempimage.override = override = aoverride
	else if(override)
		tempimage.override = override

	if(aname)
		tempimage.name = name = aname
	else if(name)
		tempimage.name = name

	if(asuffix)
		tempimage.suffix = suffix = asuffix
	else if(suffix)
		tempimage.suffix = suffix

	//Save these for later
	rel_set(src, nameof(holder), aholder)
	if(aicon)
		icon = aicon
	if(icon_state)
		icon_state = aicon_state

	my_image = tempimage

	register_entopic()

CAPABILITIES(/datum/entopic)
	ref_one(nameof(holder), /atom, weak = TRUE)

// it is unregistered from its viewers.
/datum/entopic/on_destroy(force as num)
	unregister_entopic()
	..()

/datum/entopic/proc/register_entopic() as null
	if(registered || !my_image)
		return

	registered = TRUE
	LAZYADD(GLOB.entopic_images, my_image)
	for(var/mob/M as anything in REGISTRY_MEMBERS(REGISTRY_ENTOPIC_USERS))
		if(M.client)
			client_images_add(M.client, my_image)

/datum/entopic/proc/unregister_entopic() as null
	if(!registered || !my_image)
		return

	registered = FALSE
	if(GLOB.entopic_images)
		GLOB.entopic_images -= my_image
	for(var/mob/M as anything in REGISTRY_MEMBERS(REGISTRY_ENTOPIC_USERS))
		if(M.client)
			client_images_remove(M.client, my_image)

/datum/entopic/proc/show() as null
	if(!my_image)
		return

	my_image.mouse_opacity = 1
	my_image.invisibility = INVISIBILITY_NONE
	my_image.alpha = alpha
	my_image.override = override

/datum/entopic/proc/hide() as null
	if(!my_image)
		return

	my_image.mouse_opacity = 0
	my_image.invisibility = INVISIBILITY_ABSTRACT
	my_image.alpha = 0
	my_image.override = FALSE

//////////////////////////////////////
// Debug helper stuff
/obj/item/entopic_debug
	name = "Entopic Debugger"
	desc = "You shouldn't see this..."
	icon = 'icons/obj/machines/ar_elements.dmi'
	icon_state = "proj0"

	var/datum/entopic/ent_debug

CAPABILITIES(/obj/item/entopic_debug)
	owns_one(nameof(ent_debug), /datum/entopic, starts = PROC_REF(make_ent_debug))

/// The starting entopic (owns_one(starts =)).
/obj/item/entopic_debug/proc/make_ent_debug(current /*: /datum|path|null */) as /datum/entopic
	return new /datum/entopic(aholder = src, aicon = icon, aicon_state = "holo_Jin")
