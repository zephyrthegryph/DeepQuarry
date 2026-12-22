
/obj/item/gps
	name = "global positioning system"
	desc = "Triangulates the approximate co-ordinates using a nearby satellite network. Alt+click to toggle power."
	icon = 'icons/obj/gps.dmi'
	icon_state = "gps-gen"
	w_class = ITEMSIZE_TINY
	MATERIAL_BULK(MAT_STEEL, 500)

	var/gps_tag = "GEN0" as text
	var/long_range = FALSE as num		// If true, can see farther, depending on get_map_levels().
	var/local_mode = FALSE as num		// If true, only GPS signals of the same Z level are shown.
	var/hide_signal = FALSE as num		// If true, signal is not visible to other GPS devices.
	var/can_hide_signal = FALSE as num	// If it can toggle the above var.

	var/list/tracking_devices //: list(text = null|text)
	var/list/showing_tracked_names //: list(text = num)
	var/obj/compass_holder/compass
	var/theme as text|null

	///Var for attack_self chain
	var/special_handling = FALSE as num

REGISTRY_MEMBERSHIP(/obj/item/gps, REGISTRY_GPS)
/// Will not show other signals or emit its own signal if false.
/obj/item/gps/var/tracking = FALSE as num
/// The mob carrying it (a relation view).
/obj/item/gps/var/mob/holder

/obj/item/gps/proc/check_visible_to_holder() as num
	. = (holder_ref() && (holder_ref().get_active_hand() == src || holder_ref().get_inactive_hand() == src))

/obj/item/gps/proc/update_holder() as null

	if(holder_ref() && loc != holder_ref())
		unobserve(holder_ref(), /datum/notice/movable_attempted_move, src)
		client_screen_remove(holder_ref().client, compass)
		rel_clear(src, nameof(holder))

	if(istype(loc, /mob))
		rel_set(src, nameof(holder), loc)
		observe(holder_ref(), /datum/notice/movable_attempted_move, src, then(PROC_REF(on_holder_moved)))
		add_recursive_move(holder_ref())

	if(holder_ref() && tracking)
		if(holder_ref().client)
			if(check_visible_to_holder())
				client_screen_include(holder_ref().client, compass)
			else
				client_screen_remove(holder_ref().client, compass)
	else
		if(holder_ref()?.client)
			client_screen_remove(holder_ref().client, compass)

/obj/item/gps/pickup()
	. = ..()
	update_holder()

/obj/item/gps/equipped_robot()
	. = ..()
	update_holder()

/obj/item/gps/equipped()
	. = ..()
	update_holder()

/obj/item/gps/dropped(mob/user, equipping as num, slot as text)
	. = ..()
	update_holder()

/obj/item/gps/proc/gps_step(datum/act/timer/A) as null
	update_holder()
	if(holder_ref())
		update_compass(src)

/// A GPS works unless a pulse knocked it out (emp_disable() holds it down).
STAT(/obj/item/gps, operable, ALL, virtual = TRUE)

/// It is named for its tag (derives(), at init).
/obj/item/gps/proc/tagged_name() as text
	return "global positioning system ([gps_tag])"

CAPABILITIES(/obj/item/gps)
	setup(PROC_REF(update_holder))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	ref_one(nameof(holder))
	// The compass refreshes while a carried GPS is tracking.
	every(2 SECONDS, then(PROC_REF(gps_step)), when = all_of(nameof(tracking), nameof(holder)))
	op("power", ui_act(), then(PROC_REF(ui_act_power)))
	op("localMode", ui_act(), then(PROC_REF(ui_act_localmode)))
	owns_one(nameof(compass), starts = /obj/compass_holder)
	op("toggle_tracking", hand(), gesture(GESTURE_ALT), needs(req_adjacent()), then(PROC_REF(tracking_toggled)))
	emp_disable(5 MINUTES)
	on_change(STAT_OPERABLE, ANY, then(PROC_REF(emp_state_changed)))
	interface("Gps", state = nameof(GLOB.tgui_inventory_state))
	ui_shape(theme = nullable(schema_text()), currentArea = schema_text(), power = bool(), tag = schema_text(), localMode = bool(), currentCoords = schema_text(), currentZName = schema_text(), canHide = bool(), isHidden = bool(), signals = list_of(row(ref = num(), gpsTag = schema_text(), areaName = schema_text(), zName = schema_text(), local = bool(), trackingColor = nullable(schema_text()), trackingName = bool(), degrees = nullable(int()), coords = nullable(schema_text()), dist = nullable(num()))))
	without("ui_open")
	op("rename", ui_act("rename", arg("value", schema_text(4096))), then(PROC_REF(ui_act_rename)))
	op("hideSignal", ui_act("hideSignal"), then(PROC_REF(ui_act_hidesignal)))
	op("trackLabel", ui_act("trackLabel", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_tracklabel)))
	op("stopTrack", ui_act("stopTrack", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_stoptrack)))
	op("startTrack", ui_act("startTrack", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_starttrack)))
	op("trackColor", ui_act("trackColor", arg("color", schema_text(4096)), arg("ref", schema_text(4096))), then(PROC_REF(ui_act_trackcolor)))
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	derives(nameof(name), PROC_REF(tagged_name))

// the GPS leaves its holder's tracking.
/obj/item/gps/on_destroy(force as num)
	update_holder()
	..()

/obj/item/gps/proc/can_track(obj/item/gps/other, reachable_z_levels) as num
	if(!other.tracking || emp_disabled(other) || other.hide_signal || is_vore_jammed(other))
		return FALSE
	var/turf/origin = get_turf(src)
	var/turf/target = get_turf(other)
	if(!istype(origin) || !istype(target))
		return FALSE
	// A page of the exterior route counts as the level of its deck (exterior_level(); its own z without a route).
	var/origin_z = exterior_level(origin)
	var/target_z = exterior_level(target)
	if(origin_z == target_z)
		return TRUE
	if(local_mode)
		return FALSE
	reachable_z_levels = reachable_z_levels || using_map.get_map_levels(origin_z, long_range)
	return (target_z in reachable_z_levels)

/// Hooked on the holder's movement.
/obj/item/gps/proc/on_holder_moved(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/atom/movable/source = A.target
	update_compass(source)

/// The HUD compass: a waypoint per tracked unit, shown when the unit is on this GPS's level. A waypoint stands where the unit is seen from here
/// (gps_offset(): through the exterior route's seams, so a unit on another page of the deck or on the deck itself is placed at its bearing and
/// distance, not at the raw coordinates of the storage under its page), in this GPS's own frame.
/obj/item/gps/proc/update_compass(atom/movable/source) as null
	SHOULD_NOT_SLEEP(TRUE)
	compass.hide_waypoints(FALSE)
	var/turf/my_turf = get_turf(src)
	for(var/thing in tracking_devices)
		var/obj/item/gps/gps = handle_get(thing)
		if(!istype(gps) || QDELETED(gps))
			remove_tracking_devices(thing)
			remove_showing_tracked_names(thing)
			continue
		var/turf/gps_turf = get_turf(gps)
		var/gps_tag = LAZYACCESS(showing_tracked_names, thing) ? gps.gps_tag : null
		var/list/offset /*: list(num) */ = gps_offset(my_turf, gps_turf)
		if(offset)
			var/wx = my_turf.x + offset[1]
			var/wy = my_turf.y + offset[2]
			if(gps_turf.z != my_turf.z)
				var/datum/compass_waypoint/old = LAZYACCESS(compass.compass_waypoints, thing)
				if(!old || old.x != wx || old.y != wy)
					log_mapping("exterior: the compass of GPS [src.gps_tag] places [gps.gps_tag] across a seam: offset [offset[1]],[offset[2]] from z[my_turf.z] [my_turf.x],[my_turf.y] (the unit is on z[gps_turf.z])")
			compass.set_waypoint(thing, gps_tag, wx, wy, my_turf.z, LAZYACCESS(tracking_devices, thing))
		else if(istype(gps_turf))
			compass.set_waypoint(thing, gps_tag, gps_turf.x, gps_turf.y, gps_turf.z, LAZYACCESS(tracking_devices, thing))
		else
			compass.set_waypoint(thing, gps_tag, 0, 0, 0, LAZYACCESS(tracking_devices, thing))
		if(offset && can_track(gps))
			compass.show_waypoint(thing)
	compass.rebuild_overlay_lists()

/obj/item/gps/proc/tracking_toggled(datum/act/op/A) as num
	toggletracking(A.actor)
	return OP_OK

/obj/item/gps/proc/toggletracking(mob/living/user) as null
	if(!istype(user))
		return
	if(emp_disabled(src))
		to_chat(user, "It's busted!")
		return

	toggle_tracking()
	if(tracking)
		to_chat(user, "[src] is now tracking, and visible to other GPS devices.")
	else
		to_chat(user, "[src] is no longer tracking, or visible to other GPS devices.")

/obj/item/gps/proc/toggle_tracking() as null
	set_tracking(!tracking)
	if(tracking)
		update_compass(src)
	else
		update_compass(src)
	update_holder()

/// A pulse knocked it out (it shows "emp") or its outage ended (it says so).
/obj/item/gps/proc/emp_state_changed(datum/act/A) as null
	if(!emp_disabled(src))
		visible_message("\The [src] appears to be functional again.")

/obj/item/gps/proc/appearance_gps_state() as text
	if(emp_disabled(src))
		return "emp"
	if(tracking)
		return "working"
	return ""

/// The look (the draw sweep: from its layers).
/obj/item/gps/draw(datum/look/look)
	..()
	switch("[appearance_gps_state()]")
		if("emp")
			look.overlay("emp")
		if("working")
			look.overlay("working")

/obj/item/gps/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(special_handling)
		return FALSE

	tgui_interact(user)

/obj/item/gps/ui_static_data(datum/act/eval/A)
	. = ..()
	.["theme"] = theme || robot_holder_theme(src)

// Compiles all the data not available directly from the GPS
// Like the positions and directions to all other GPS units

/// /obj/item/gps's window data.
/obj/item/gps/ui_data(datum/act/eval/A)

	var/turf/curr = get_turf(src)
	var/area/my_area = get_area(src)
	// On the exterior route the place is the canonical cell on its deck's level (exterior_position()); without one, the turf's own x, y, z.
	var/list/here /*: tuple(text, text, num) */ = gps_place(curr)
	var/curr_z = here[3]

	var/list/data = list(
		"currentArea" = strip_improper(my_area.name),
		"power" = tracking,
		"tag" = gps_tag,
		"localMode" = local_mode,
		"currentCoords" = gps_coords_text(here),
		"currentZName" = strip_improper(using_map.get_zlevel_name(curr_z)),
		"canHide" = can_hide_signal,
		"isHidden" = hide_signal
	)

	var/z_level_det = using_map.get_map_levels(curr_z, long_range)
	var/list/gps_list = list()
	for(var/obj/item/gps/current_gps in REGISTRY_MEMBERS(REGISTRY_GPS) - src)

		if(!can_track(current_gps, z_level_det))
			continue

		var/area/gps_area = get_area(current_gps)
		var/turf/gps_turf = get_turf(current_gps)
		var/list/there /*: tuple(text, text, num) */ = gps_place(gps_turf)
		var/gps_z = there[3]

		var/is_local = (curr_z == gps_z)
		var/dist = exterior_dist(curr, gps_turf)
		var/is_poi = istype(current_gps, /obj/item/gps/internal/poi)

		if(is_poi && is_local)
			dist = round(dist, 10)

		var/list/gps_data /*: list(text = null|num|text) */ = list(
			"ref" = handle_of(current_gps),
			"gpsTag" = current_gps.gps_tag,
			"areaName" = strip_improper(gps_area.get_name()),
			"zName" = strip_improper(using_map.get_zlevel_name(gps_z)),
			"local" = is_local,
			"trackingColor" = LAZYACCESS(tracking_devices, "[handle_text(handle_of(current_gps))]"),
			"trackingName" = !!LAZYACCESS(showing_tracked_names, "[handle_text(handle_of(current_gps))]"),
		)

		if(!is_poi || is_local)
			gps_data["degrees"] = round(exterior_angle(curr, gps_turf))
			gps_data["coords"] = gps_coords_text(there)
			gps_data["dist"] = dist

		UNTYPED_LIST_ADD(gps_list, gps_data)

	data["signals"] = gps_list

	return data

/// The "x, y, z" a GPS shows for a place (gps_place()).
/obj/item/gps/proc/gps_coords_text(list/at /*: tuple(text, text, num) */) as text
	return "[at[1]], [at[2]], [at[3]]"

/// Where a locator (the GPS window and compass, the communicator's GPS and custodial locator) reads turf T to be: list(x text, y text, level).
/// On the live exterior route, its canonical cell on its deck's level (exterior_position()); else T's own x, y, z, as they always were.
/proc/gps_place(turf/T) as /list /*returns: tuple(text, text, num)*/
	var/list/at /*: tuple(text, text, num) */ = exterior_position(T)
	if(at)
		return at
	return list("[T.x]", "[T.y]", T.z)

/// One coordinate of a place (gps_place()) as a number for a window that takes numbers; null on a far page's frame, whose "page:cell" text is
/// no DM number (text2num() would read its page part alone).
/proc/gps_place_number(coord as text) as num|null
	if(findtext(coord, ":"))
		return null
	return text2num(coord)

/// Where a locator at turf A sees turf B, list(dx, dy) in tiles, when B is on A's level: through the exterior route's seams (exterior_frame_delta():
/// B on another page of A's deck, or on the deck while A is on a page), else B's raw offset on A's own z. Null for another level or a missing turf
/// (a locator shows no bearing there, as it never did).
/proc/gps_offset(turf/A, turf/B) as /list /*returns: list(num)*/
	if(!A || !B)
		return null
	var/list/d /*: list(num) */ = exterior_frame_delta(A, B)
	if(d)
		return list(d[1], d[2])
	if(A.z == B.z)
		return list(B.x - A.x, B.y - A.y)
	return null

/obj/item/gps/proc/ui_act_power(datum/act/op/A) as num
	toggle_tracking()
	return OP_OK

/obj/item/gps/proc/ui_act_rename(datum/act/op/A, value as text) as num
	var/new_name = sanitize(value, 11)
	if(!new_name)
		return FALSE
	set_gps_tag(uppertext(new_name))
	name = "global positioning system ([gps_tag])"
	return TRUE

/obj/item/gps/proc/ui_act_localmode(datum/act/op/A) as num
	set_local_mode(!local_mode)
	return OP_OK

/obj/item/gps/proc/ui_act_hidesignal(datum/act/op/A) as num
	if(!can_hide_signal)
		return FALSE
	set_hide_signal(!hide_signal)
	return TRUE

/obj/item/gps/proc/ui_act_tracklabel(datum/act/op/A, ref as text) as num
	var/gps_ref = ref
	if(!gps_ref)
		return FALSE
	// Only a tracked device's label can be shown.
	if(LAZYACCESS(tracking_devices, gps_ref) && !LAZYACCESS(showing_tracked_names, gps_ref))
		set_showing_tracked_names_at(gps_ref, TRUE)
	else
		remove_showing_tracked_names(gps_ref)
	return TRUE

/obj/item/gps/proc/ui_act_stoptrack(datum/act/op/A, ref as text) as num
	var/gps_ref = ref
	if(!gps_ref)
		return FALSE
	compass.clear_waypoint(gps_ref)
	remove_tracking_devices(gps_ref)
	remove_showing_tracked_names(gps_ref)
	update_compass(src)
	return TRUE

/obj/item/gps/proc/ui_act_starttrack(datum/act/op/A, ref as text) as num
	var/datum/referent = handle_get(ref)
	if(!istype(referent, /obj/item/gps))
		return FALSE
	var/obj/item/gps/gps = referent
	var/gps_ref = "[handle_text(handle_of(gps))]"
	set_tracking_devices_at(gps_ref, "#00ffff")
	set_showing_tracked_names_at(gps_ref, TRUE)
	update_compass(src)
	return TRUE

/obj/item/gps/proc/ui_act_trackcolor(datum/act/op/A, color as text, ref as text) as num
	var/datum/referent = handle_get(ref)
	if(!istype(referent, /obj/item/gps))
		return FALSE
	var/obj/item/gps/gps = referent
	var/gps_ref = "[handle_text(handle_of(gps))]"
	var/new_colour = sanitize_hexcolor(color)
	if(!new_colour)
		return FALSE
	set_tracking_devices_at(gps_ref, new_colour)
	update_compass(src)
	return TRUE

/obj/item/gps/on // Defaults to off to avoid polluting the signal list with a bunch of GPSes without owners. If you need to spawn active ones, use these.
	tracking = TRUE

/obj/item/gps/command
	icon_state = "gps-com"
	gps_tag = "COM0"

/obj/item/gps/security
	icon_state = "gps-sec"
	gps_tag = "SEC0"

/obj/item/gps/security/hos
	icon_state = "gps-sec-hos"
	gps_tag = "HOS0"

/obj/item/gps/medical
	icon_state = "gps-med"
	gps_tag = "MED0"

/obj/item/gps/medical/on
	tracking = TRUE

/obj/item/gps/medical/cmo
	icon_state = "gps-med-cmo"
	gps_tag = "CMO0"

/obj/item/gps/science
	icon_state = "gps-sci"
	gps_tag = "SCI0"

/obj/item/gps/science/rd
	icon_state = "gps-sci-rd"
	gps_tag = "RD0"

/obj/item/gps/engineering
	icon_state = "gps-eng"
	gps_tag = "ENG0"

/obj/item/gps/engineering/atmos
	icon_state = "gps-eng-atm"
	gps_tag = "ATM0"

/obj/item/gps/engineering/ce
	icon_state = "gps-eng-ce"
	gps_tag = "CE0"

/obj/item/gps/mining
	icon_state = "gps-mine"
	gps_tag = "MINE0"
	desc = "A positioning system helpful for rescuing trapped or injured miners, keeping one on you at all times while mining might just save your life. Alt+click to toggle power."

/obj/item/gps/explorer
	icon_state = "gps-exp"
	gps_tag = "EXP0"
	desc = "A positioning system helpful for rescuing trapped or injured explorers, keeping one on you at all times while exploring might just save your life. Alt+click to toggle power."

/obj/item/gps/robot
	icon_state = "gps-borg"
	gps_tag = "SYNTH0"
	desc = "A synthetic internal positioning system. Used as a recovery beacon for damaged synthetic assets, or a collaboration tool for mining or exploration teams. \
	Alt+click to toggle power."
	tracking = TRUE // On by default.

/obj/item/gps/internal // Base type for immobile/internal GPS units.
	icon_state = "internal"
	gps_tag = "Eerie Signal"
	desc = "Report to a coder immediately."
	invisibility = INVISIBILITY_MAXIMUM
	tracking = TRUE // Meant to point to a location, so it needs to be on.
	anchored = TRUE

/obj/item/gps/internal/poi
	gps_tag = "Unidentified Signal"
	desc = "A signal that seems forboding."

/obj/item/gps/syndie
	icon_state = "gps-syndie"
	gps_tag = "NULL"
	desc = "A positioning system that has extended range and can detect other GPS device signals without revealing its own. How that works is best left a mystery. Alt+click to toggle power."
	long_range = TRUE
	hide_signal = TRUE
	can_hide_signal = TRUE
	theme = "syndicate"


/// Relation view: holder (reads null once it is gone).
/obj/item/gps/proc/holder_ref() as /mob
	return holder
