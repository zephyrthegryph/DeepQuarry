/datum/asset/simple/maint_recycler
	assets = list(
		"recycle.gif" = 'code/content/maint_recycler/tgui/recycle.gif',
		"logo.png" = 'code/content/maint_recycler/tgui/logo.png',
	)

/obj/effect/overlay/recycler
	anchored = TRUE
	plane = FLOAT_PLANE
	layer = FLOAT_LAYER //over the inserted items.
	vis_flags = VIS_INHERIT_ID
	appearance_flags = KEEP_TOGETHER | LONG_GLIDE | PASS_MOUSE


/datum/asset/spritesheet_batched/maint_vendor
	name = "MaintVendor"

/datum/asset/spritesheet_batched/maint_vendor/create_spritesheets()
	insert_all_icons("", 'code/content/maint_recycler/icons/vendor_entries.dmi', prefix_with_dirs = FALSE)


GLOBAL_LIST_EMPTY(recycler_vendor_locations) //: list(/turf)

GLOBAL_LIST_EMPTY(recycler_locations) //: list(/turf)

/obj/effect/recycler_beacon
	icon = 'code/content/maint_recycler/icons/maint_recycler.dmi'
	icon_state = "marker"
	invisibility = INVISIBILITY_ABSTRACT
	mouse_opacity = 0
	density = 0
	anchored = 1

CAPABILITIES(/obj/effect/recycler_beacon)
	map_resolver(GLOBAL_PROC_REF(resolve_recycler_beacon))

/// The map resolver of recycler beacons: a row in GLOB.recycler_locations.
/proc/resolve_recycler_beacon(atom/loc, path /*: path */, list/varedits /*: list(text = json|path|/file|/icon|/datum) */) as num
	var/turf/marker_turf = get_turf(loc)
	LAZYOR(GLOB.recycler_locations, marker_turf)
	return TRUE

/obj/effect/recycler_vendor_beacon
	icon = 'code/content/maint_recycler/icons/maint_vendor.dmi'
	icon_state = "marker"
	invisibility = INVISIBILITY_ABSTRACT
	pixel_x = -8
	mouse_opacity = 0
	density = 0
	anchored = 1

CAPABILITIES(/obj/effect/recycler_vendor_beacon)
	setup(PROC_REF(register_location))

/// The vendor may be placed on this beacon's turf.
/obj/effect/recycler_vendor_beacon/proc/register_location() as null
	var/turf/marker_turf = get_turf(src)
	LAZYOR(GLOB.recycler_vendor_locations, marker_turf)
