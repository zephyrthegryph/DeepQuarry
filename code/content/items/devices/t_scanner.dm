#define overlay_cache_LEN 50

/obj/item/t_scanner
	name = "\improper T-ray scanner"
	desc = "A terahertz-ray emitter and scanner used to detect underfloor objects such as cables and pipes."
	icon = 'icons/obj/device.dmi'
	icon_state = "t-ray0"
	item_state = "t-ray"
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_STEEL, 150)

	var/scan_range = 1 as num

	var/alist/active_scanned /* assoc list of handles (handle_of) of the objects being scanned, mapped to their overlay */ //: alist(num = /image)
	var/client/user_client //since making sure overlays are properly added and removed is pretty important, so we track the current user explicitly
	var/flicker = 0 as num


/obj/item/t_scanner/var/on = 0 as num
/// The look (the draw sweep: from its template).
/obj/item/t_scanner/draw(datum/look/look)
	..()
	look.state("t-ray[on]")

CAPABILITIES(/obj/item/t_scanner)
	configure(item_worn(slots = SLOT_BELT))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	// Scans underfloor objects while switched on.
	every(2 SECONDS, then(PROC_REF(t_scanner_step)), when = nameof(on))
	op("power", in_hand(), label("Toggle T-ray scanner"), then(PROC_REF(scanner_power_requested)))
	ref_one(nameof(user_client))

/obj/item/t_scanner/proc/scanner_power_requested(datum/act/op/A) as num
	set_active(!on)
	return OP_OK

/obj/item/t_scanner/proc/set_active(active as num) as null
	set_on(active)
	if(on)
		flicker = 0
	else
		set_user_client(null)

//If reset is set, then assume the client has none of our overlays, otherwise we only send new overlays.
/obj/item/t_scanner/proc/t_scanner_step(datum/act/timer/A) as null
	//handle clients changing
	var/client/loc_client = null
	if(ismob(src.loc))
		var/mob/M = src.loc
		loc_client = M.client
	set_user_client(loc_client)

	//no sense processing if no-one is going to see it.
	if(!user_client()) return

	//get all objects in scan range
	var/list/scanned /*: list(/obj) */ = get_scanned_objects(scan_range)
	var/alist/scanned_by_h = alist()
	for(var/obj/O in scanned)
		var/object_h = handle_of(O)
		if(object_h)
			scanned_by_h[object_h] = O
	var/list/update_remove = list()
	for(var/object_h in active_scanned)
		if(!scanned_by_h[object_h])
			update_remove += object_h

	//Add new overlays
	for(var/object_h in scanned_by_h)
		if(ALAZYACCESS(active_scanned, object_h))
			continue
		var/obj/O = scanned_by_h[object_h]
		var/image/overlay = get_overlay(O)
		ALAZYSET(active_scanned, object_h, overlay)
		user_client().images += overlay

	//Remove stale overlays
	for(var/object_h in update_remove)
		user_client().images -= ALAZYACCESS(active_scanned, object_h)
		LAZYREMOVE(active_scanned, object_h)

	//Flicker effect
	for(var/object_h in active_scanned)
		var/image/overlay = ALAZYACCESS(active_scanned, object_h)
		if(flicker)
			overlay.alpha = 0
		else
			overlay.alpha = 128
	flicker = !flicker

//creates a new overlay for a scanned object
/obj/item/t_scanner/proc/get_overlay(obj/scanned) as /image
	//Use a cache so we don't create a whole bunch of new images just because someone's walking back and forth in a room.
	//Also means that images are reused if multiple people are using t-rays to look at the same objects.
	// Keyed by the scanned object's handle: a cache entry never keeps a deleted object alive.
	var/scanned_token = handle_of(scanned)
	if(scanned_token && (scanned_token in GLOB.overlay_cache))
		. = GLOB.overlay_cache[scanned_token]
	else
		var/image/I = image(loc = scanned, icon = scanned.icon, icon_state = scanned.icon_state, layer = HUD_LAYER)

		//Pipes are special
		if(istype(scanned, /obj/machinery/atmospherics/pipe))
			var/obj/machinery/atmospherics/pipe/P = scanned
			I.color = P.pipe_color
			I = look_composed_image(I, P.overlays)

		I.alpha = 128
		I.mouse_opacity = 0
		. = I

	// Add it to cache, cutting old entries if the list is too long
	if(scanned_token)
		GLOB.overlay_cache[scanned_token] = .
	var/excess = length(GLOB.overlay_cache) - overlay_cache_LEN
	if(excess > 0)
		var/list/stale /*: list(num|text) */ = list()
		for(var/cached_h in GLOB.overlay_cache)
			stale += cached_h
			if(length(stale) >= excess)
				break
		if(GLOB.overlay_cache)
			GLOB.overlay_cache -= stale

/obj/item/t_scanner/proc/get_scanned_objects(scan_dist as num) as /list /*returns: list(/obj)*/
	. = list()

	var/turf/center = get_turf(src.loc)
	if(!center) return

	for(var/turf/T in exterior_range(scan_range, center))
		if(!!T.is_plating())
			continue

		for(var/obj/O in contents_of(T))
			if(O.level != 1)
				continue
			if(!O.invisibility)
				continue //if it's already visible don't need an overlay for it
			. += O

/obj/item/t_scanner/proc/set_user_client(client/new_client) as null
	if(new_client == user_client())
		return
	if(user_client())
		for(var/scanned in active_scanned)
			user_client().images -= ALAZYACCESS(active_scanned, scanned)
	if(new_client)
		for(var/scanned in active_scanned)
			client_images_add(new_client, ALAZYACCESS(active_scanned, scanned))
	else
		active_scanned = null

	rel_set(src, nameof(user_client), new_client)

/obj/item/t_scanner/dropped(mob/user, equipping as num, slot as text)
	if(equipping)
		return ..()
	set_user_client(null)
	..()

MATERIAL_MIX(/obj/item/t_scanner/upgraded, list(MAT_STEEL = 500, MAT_PHORON = 150))
/obj/item/t_scanner/upgraded
	name = "Upgraded T-ray Scanner"
	desc = "An upgraded version of the terahertz-ray emitter and scanner used to detect underfloor objects such as cables and pipes."
	scan_range = 3

MATERIAL_MIX(/obj/item/t_scanner/advanced, list(MAT_STEEL = 1200, MAT_PHORON = 200, MAT_SILVER = 250))
/obj/item/t_scanner/advanced
	name = "Advanced T-ray Scanner"
	desc = "An advanced version of the terahertz-ray emitter and scanner used to detect underfloor objects such as cables and pipes."
	scan_range = 7


#undef overlay_cache_LEN

/// Relation view: user client (reads null once it is gone).
/obj/item/t_scanner/proc/user_client() as /client
	return user_client
