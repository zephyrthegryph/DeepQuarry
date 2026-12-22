/obj/item/mapping_unit/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("The device shows other powered-on mapping units and activated mapping beacons, but only of the same 'type': \
	normal units show normal beacons and units, ERT units show ERT ones, etc.") + additional_information)

/obj/item/mapping_unit
	name = "mapping unit"
	desc = "A portable mapping unit, capable of locating other similar units on a map. Also has a short-range sonar mapping system."
	icon = 'icons/obj/device.dmi'
	icon_state = "mapping_unit"
	item_state = null
	w_class = ITEMSIZE_SMALL

	//Holomap stuff
	var/marker_prefix = "basic" as text
	var/base_prefix = "basic" as text
	var/map_color = null //: text|null
	var/mapper_filter = HOLOMAP_FILTER_STATIONMAP as num

	var/list/prefix_update_head //: list(text=text)
	var/list/prefix_update_rig //: list(text=text)

	// These are local because they are different for every holochip.
	// The maps and icons are all pixel_x and pixel_y'd so we're in the center.
	var/list/map_image_cache //: list(text = /atom/movable/screen/mapper/map)
	var/list/icon_image_cache //: list(text = /atom/movable/screen/mapper/marker)

	var/pinging = FALSE as num
	var/global/icon/mask_icon
	var/atom/movable/screen/mapper/extras_holder/extras_holder
	var/hud_frame_hint as text|null

	var/datum/mini_hud/mapper/hud_datum
	var/atom/movable/screen/movable/mapper_holder/hud_item

	var/obj/item/cell/cell
	var/cell_type = /obj/item/cell/device //: path /obj/item/cell
	var/power_usage = 0.5 as num // Usage per map scan (doubled for ping mode)
	var/uses_power = 1 as num // If it uses power at all

	var/list/debug_mappers_list //: list(/obj/item/mapping_unit)
	var/list/debug_beacons_list //: list(/obj/item/holomap_beacon)


CAPABILITIES(/obj/item/mapping_unit)
	cell_grid(w = 1, h = 2, holds = nameof(cell))
	setup(PROC_REF(prepare_mapper_images))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	every(2 SECONDS, then(PROC_REF(mapping_unit_step)), when = nameof(updating))
	owns_one(nameof(cell), /obj/item/cell, starts = PROC_REF(make_cell))
	owns_one(nameof(extras_holder), /atom/movable/screen/mapper/extras_holder, starts = /atom/movable/screen/mapper/extras_holder, starts_args = NO_LOC)
	owns_one(nameof(hud_datum), /datum/mini_hud/mapper)
	ref_one(nameof(hud_item), /atom/movable/screen/movable/mapper_holder)
	owns_many(nameof(icon_image_cache))
	owns_many(nameof(map_image_cache))
	op("hand", hand(), label("Use"), then(PROC_REF(interaction_hand)))
	op("self", in_hand(), label("Use"), needs(req(PROC_REF(can_use_mapper_holds))), then(PROC_REF(interaction_self)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))

/obj/item/mapping_unit/operative
	name = "nuclear operative mapping unit"
	icon_state = "mapping_unit_op"
	marker_prefix = "op"
	mapper_filter = HOLOMAP_FILTER_NUKEOPS
	hud_frame_hint = "_op"

/obj/item/mapping_unit/ert
	name = "emergency response team mapping unit"
	icon_state = "mapping_unit_ert"
	marker_prefix = "ert"
	mapper_filter = HOLOMAP_FILTER_ERT
	hud_frame_hint = "_ert"

	prefix_update_head = list(
		"/obj/item/clothing/head/helmet/ert/command" = "ertc",
		"/obj/item/clothing/head/helmet/ert/security" = "erts",
		"/obj/item/clothing/head/helmet/ert/engineer" = "erte",
		"/obj/item/clothing/head/helmet/ert/medical" = "ertm",
	)

	prefix_update_rig = list(
		"/obj/item/rig/ert" = "ertc",
		"/obj/item/rig/ert/security" = "erts",
		"/obj/item/rig/ert/engineer" = "erte",
		"/obj/item/rig/ert/medical" = "ertm"
	)

/obj/item/mapping_unit/proc/prepare_mapper_images() as null
	base_prefix = marker_prefix

	if(!mask_icon)
		mask_icon = icon('icons/effects/64x64.dmi', "mapper_mask")


	var/atom/movable/screen/mapper/marker/mark = new()
	mark.set_icon('icons/effects/64x64.dmi')
	mark.set_icon_state("mapper_none")
	mark.set_layer(10)
	rel_add(src, nameof(icon_image_cache), mark, "bad")

	var/atom/movable/screen/mapper/map/tmp = new()
	var/icon/canvas = icon(HOLOMAP_ICON, "blank")
	canvas.Crop(1,1,world.maxx,world.maxy)
	canvas.DrawBox("#A7BE97",1,1,world.maxx,world.maxy)
	tmp.set_icon(canvas)
	rel_add(src, nameof(map_image_cache), tmp, "bad")


	var/list/mappers /*: list(/datum) */ = REGISTRY_MEMBERS(REGISTRY_MAPPING_UNITS)
	debug_mappers_list = mappers
	var/list/beacons /*: list(/datum) */ = REGISTRY_MEMBERS(REGISTRY_MAPPING_BEACONS)
	debug_beacons_list = beacons


// its map display is torn down.
/obj/item/mapping_unit/on_destroy(force as num)
	last_run()
	..()

/obj/item/mapping_unit/dropped(mob/user, equipping as num, slot as text)
	..()
	if(loc != user) // Not just a juggle
		hide_device()

/// Requirement: a humanoid user (an unconscious one is ignored silently by the effect).
/obj/item/mapping_unit/proc/can_use_mapper(mob/user, atom/target, obj/item/held) as num|text
	if(user.stat != CONSCIOUS)
		return TRUE
	if(!ishuman(user))
		return "only humanoids can use this device"
	return TRUE

/// Old attack_self.
/// Requirement: answers null to allow or a reason.
/obj/item/mapping_unit/proc/can_use_mapper_holds(datum/act/op/A) /*returns: text|path|/datum/msg*/
	var/answer = can_use_mapper(A.actor, src, A.held)
	if(!istext(answer) && answer)
		return null
	return req_refusal_value(answer, /datum/msg/req_failed)

/// Why can_use_mapper_holds refuses: the legacy check's text, else the clause's own reason.
/obj/item/mapping_unit/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.stat != CONSCIOUS)
		return TRUE

	var/mob/living/carbon/human/H = user

	if(!ishuman(loc) || user != loc)
		to_chat(H, span_warning("This device needs to be on your person."))

	if(hud_datum?.main_hud())
		hide_device()
		to_chat(H, span_notice("You put \the [src] away."))
	else
		show_device(H)
		to_chat(H, span_notice("You hold \the [src] where you can see it."))
	return TRUE

/// Old attack_hand.
/obj/item/mapping_unit/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(cell && user.get_inactive_hand() == src) // click with empty off hand
		to_chat(user,span_notice("You eject \the [cell] from \the [src]."))
		user.put_in_hands(cell)
		rel_take(src, nameof(cell))
		if(updating)
			stop_updates()
	else
		return OP_DECLINE
	return TRUE

/// Old attackby.
/obj/item/mapping_unit/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/W = A.held
	if(istype(W,cell_type) && !cell)
		if(!move_into(src, nameof(src.cell), W, user))
			return OP_PASS
		to_chat(user,span_notice("You insert \the [cell] into \the [src]."))
	return OP_PASS

/obj/item/mapping_unit/proc/first_run(mob/user) as null
	rel_set(src, nameof(hud_datum), new /datum/mini_hud/mapper(user.hud_used, src))
	rel_set(src, nameof(hud_item), hud_datum.screenobjs[1])

/obj/item/mapping_unit/proc/show_device(mob/user) as null
	if(!hud_datum)
		first_run(user)
	else
		hud_datum.apply_to_hud(user.hud_used)

REGISTRY_MEMBERSHIP(/obj/item/mapping_unit, REGISTRY_MAPPING_UNITS)

/// Showing and refreshing its map (start_updates()/stop_updates()).
/obj/item/mapping_unit/var/updating = FALSE as num

/obj/item/mapping_unit/proc/start_updates() as null
	registry_join(REGISTRY_MAPPING_UNITS, src)
	set_updating(TRUE)
	refresh_map()

/obj/item/mapping_unit/proc/stop_updates() as null
	registry_leave(REGISTRY_MAPPING_UNITS, src)
	set_updating(FALSE)
	if(hud_item)
		hud_item.off(FALSE)

/obj/item/mapping_unit/proc/hide_device() as null
	hud_datum?.unapply_to_hud()

/obj/item/mapping_unit/proc/last_run() as null
	stop_updates()
	rel_clear(src, nameof(hud_item))
	rel_clear(src, nameof(hud_datum)) // its holder screen object goes with it

/obj/item/mapping_unit/proc/mapping_unit_step(datum/act/timer/A) as null
	refresh_map()

/// One refresh of the map: power, the hud's parts, then the map itself.
/obj/item/mapping_unit/proc/refresh_map() as null
	if(uses_power && !cell)
		stop_updates()
		return

	if(uses_power)
		var/power_to_use = pinging ? power_usage*2 : power_usage
		if(cell.use(power_to_use) != power_to_use) // we weren't able to use our full power_usage amount!
			visible_message(span_warning("\The [src] flickers before going dull."))
			stop_updates()
			return

	if(!hud_item || !hud_datum)
		log_runtime("Mapping device tried to update with missing hud_item or hud_datum")
		stop_updates()
		last_run()
		return

	update_holomap()

#define HOLOMAP_ERROR	0
#define HOLOMAP_YOU		1
#define HOLOMAP_OTHER	2
#define HOLOMAP_DEAD	3

/obj/item/mapping_unit/proc/update_holomap() as null
	var/turf/T = get_turf(src)
	if(!T)//nullspace begone!
		stop_updates()
		return

	var/T_x = T.x // Used many times, just grab it to avoid derefs
	var/T_y = T.y
	var/T_z = T.z

	var/atom/movable/screen/mapper/map/bgmap
	var/list/extras /*: list(/atom/movable/screen/mapper/marker|/obj) */ = list()

	var/map_cache_key = "[T_z]"
	var/badmap = FALSE
	if(!pinging && using_map && !(T_z in using_map.mappable_levels))
		map_cache_key = "bad"
		badmap = TRUE

	// Cache miss
	if(!(map_cache_key in map_image_cache))
		var/mutable_appearance/map_app = new()
		map_app.appearance_flags = PIXEL_SCALE
		map_app.plane = PLANE_HOLOMAP
		map_app.layer = HUD_LAYER
		map_app.color = map_color

		if(!holomaps_holoMiniMaps()[T_z])
			var/atom/movable/screen/mapper/map/baddo = LAZYACCESS(map_image_cache, "bad")
			map_app.icon = icon(baddo.icon)
			badmap = TRUE
		// SSholomaps did map it and we're allowed to see it
		else
			map_app.icon = icon(holomaps_holoMiniMaps()[T.z])

			// Apply markers
			var/list/marker_images /*: list(/image) */ = list()
			for(var/marker in GLOB.holomap_markers)
				var/datum/holomap_marker/holomarker = GLOB.holomap_markers[marker]
				if(holomarker.z == T_z && holomarker.filter & mapper_filter)
					var/image/markerImage = image(holomarker.icon,holomarker.id)
					markerImage.plane = FLOAT_PLANE
					markerImage.layer = FLOAT_LAYER
					markerImage.appearance_flags = RESET_COLOR|PIXEL_SCALE
					markerImage.pixel_x = holomarker.x+holomarker.offset_x
					markerImage.pixel_y = holomarker.y+holomarker.offset_y
					marker_images += markerImage
			look_composed_image(map_app, marker_images)

			var/atom/movable/screen/mapper/map/tmp = new()
			tmp.appearance = map_app
			rel_add(src, nameof(map_image_cache), tmp, map_cache_key)

	bgmap = LAZYACCESS(map_image_cache, map_cache_key)

	// The holomap moves around, the user is always in the center. This slides the holomap.
	var/offset_x = bgmap.offset_x
	var/offset_y = bgmap.offset_y
	var/slide_x = -1*T_x + offset_x
	var/slide_y = -1*T_y + offset_y
	extras_holder.set_pixel_offset(slide_x, slide_y)
	bgmap.set_pixel_offset(slide_x, slide_y)

	// Populate other mapper icons
	for(var/obj/item/mapping_unit/HC as anything in REGISTRY_MEMBERS(REGISTRY_MAPPING_UNITS))
		if(HC.mapper_filter != mapper_filter)
			continue
		var/mob_indicator = HOLOMAP_ERROR
		var/turf/TU = get_turf(HC)
		// Mapper not on a turf or elsewhere
		if(!TU || (TU.z != T_z))
			continue

		// We're the marker
		if(HC == src)
			mob_indicator = HOLOMAP_YOU

		// The marker is held by a borg
		else if(isrobot(HC.loc))
			var/mob/living/silicon/robot/R = HC.loc
			if(R.stat == DEAD)
				mob_indicator = HOLOMAP_DEAD
			else
				mob_indicator = HOLOMAP_OTHER

		// The marker is worn by a human
		else if(ishuman(HC.loc))
			var/mob/living/carbon/human/H = HC.loc
			if(H.stat == DEAD)
				mob_indicator = HOLOMAP_DEAD
			else
				mob_indicator = HOLOMAP_OTHER

		// It's not attached to anything useful
		else
			mob_indicator = HOLOMAP_DEAD

		// Ask it to update it's icon based on helmet (or whatever)
		HC.update_marker()

		// Generate the icon and apply it to the list of images to show the client
		if(mob_indicator != HOLOMAP_ERROR)

			// This is so specific because the icons are pixel_x and pixel_y only relative to OUR view of where THEY are relative to us
			var/marker_cache_key = "[handle_text(handle_of(HC))]_[HC.marker_prefix]_[mob_indicator]"

			if(!(marker_cache_key in icon_image_cache))
				var/atom/movable/screen/mapper/marker/mark = new()
				mark.set_icon_state("[HC.marker_prefix][mob_indicator]")
				rel_add(src, nameof(icon_image_cache), mark, marker_cache_key)
				switch(mob_indicator)
					if(HOLOMAP_YOU)
						mark.set_layer(3) // Above the other markers
					if(HOLOMAP_DEAD)
						mark.set_layer(2)
					else
						mark.set_layer(1)

			var/atom/movable/screen/mapper/marker/mark = LAZYACCESS(icon_image_cache, marker_cache_key)
			handle_marker(mark,TU.x,TU.y)
			extras += mark

	// Marker beacon items
	for(var/obj/item/holomap_beacon/HB as anything in REGISTRY_MEMBERS(REGISTRY_MAPPING_BEACONS))
		if(HB.mapper_filter != mapper_filter)
			continue

		var/turf/TB = get_turf(HB)
		// Marker beacon not on a turf or elsewhere
		if(!TB || (TB.z != T_z))
			continue

		var/marker_cache_key = "[handle_text(handle_of(HB))]_marker"
		if(!(marker_cache_key in icon_image_cache))
			var/atom/movable/screen/mapper/marker/mark = new()
			mark.set_icon_state("beacon")
			mark.set_layer(1)
			rel_add(src, nameof(icon_image_cache), mark, marker_cache_key)

		var/atom/movable/screen/mapper/marker/mark = LAZYACCESS(icon_image_cache, marker_cache_key)
		handle_marker(mark,TB.x,TB.y)
		extras += mark

	if(badmap)
		var/obj/O = LAZYACCESS(icon_image_cache, "bad")
		O.set_pixel_x(T_x - offset_x)
		O.set_pixel_y(T_y - offset_y)
		extras += O

	extras_holder.filters = filter(type = "alpha", icon = mask_icon, x = T_x-(offset_x*0.5), y = T_y-(offset_y*0.5))
	vis_set(extras_holder, extras)

	hud_item.update(bgmap, extras_holder, badmap ? FALSE : pinging)

/obj/item/mapping_unit/proc/update_marker() as null
	marker_prefix = base_prefix
	if (prefix_update_head)
		if(ishuman(loc))
			var/mob/living/carbon/human/H = loc
			var/obj/item/helmet = H.get_equipped_item(SLOT_ID_HEAD)
			if(helmet && ("[helmet.type]" in prefix_update_head))
				marker_prefix = prefix_update_head["[helmet.type]"]
				return
	if (prefix_update_rig)
		if(ishuman(loc))
			var/mob/living/carbon/human/H = loc
			var/obj/item/rig = H.get_rig()
			if(rig && ("[rig.type]" in prefix_update_rig))
				marker_prefix = prefix_update_rig["[rig.type]"]
				return

/obj/item/mapping_unit/proc/handle_marker(atom/movable/marker,TU_x as num,TU_y as num) as null
	marker.set_pixel_x(TU_x - 8) //16x16 icons, so to center.
	marker.set_pixel_y(TU_y - 8)
	animate(marker, alpha = 0, time = 5, easing = SINE_EASING)
	animate(alpha = 255, time = 2, easing = SINE_EASING)

/obj/item/holomap_beacon
	name = "holomap beacon"
	desc = "When active, the beacon will show itself on mapping units of the same type."
	icon_state = "holochip"
	w_class = ITEMSIZE_TINY
	var/mapper_filter = HOLOMAP_FILTER_STATIONMAP as num
	var/in_list = FALSE as num

REGISTRY_MEMBERSHIP(/obj/item/holomap_beacon, REGISTRY_MAPPING_BEACONS)

/obj/item/holomap_beacon/proc/join_mapped_beacon(datum/act/timer/A) as null
	if(in_list) // mapped in turned on
		in_list = TRUE
		registry_join(REGISTRY_MAPPING_BEACONS, src)
		set_icon_state(initial(icon_state) + (in_list ? "_on" : ""))

CAPABILITIES(/obj/item/holomap_beacon)
	after_init(0, then(PROC_REF(join_mapped_beacon)))
	op("self", in_hand(), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/holomap_beacon/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!in_list)
		in_list = TRUE
		registry_join(REGISTRY_MAPPING_BEACONS, src)
	else
		in_list = FALSE
		registry_leave(REGISTRY_MAPPING_BEACONS, src)
	set_icon_state("[initial(icon_state)][in_list ? "_on" : ""]")
	to_chat(user,span_notice("The [src] is now [in_list ? "broadcasting" : "disabled"]."))
	return TRUE

/obj/item/holomap_beacon/operative
	name = "operative holomap beacon"
	icon_state = "holochip_op"
	mapper_filter = HOLOMAP_FILTER_NUKEOPS

/obj/item/holomap_beacon/ert
	name = "ert holomap beacon"
	icon_state = "holochip_ert"
	mapper_filter = HOLOMAP_FILTER_ERT

#undef HOLOMAP_ERROR
#undef HOLOMAP_YOU
#undef HOLOMAP_OTHER
#undef HOLOMAP_DEAD

/// The starting cell (owns_one(starts =)) of a powered mapper.
/obj/item/mapping_unit/proc/make_cell(current /*: /datum|path|null */) /*returns: path*/
	if(uses_power && cell_type)
		return cell_type
