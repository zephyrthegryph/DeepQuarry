/obj/effect/overmap
	name = "map object"
	icon = 'icons/obj/overmap.dmi'
	icon_state = "object"

	/// If set to TRUE will show up on ship sensors for detailed scans
	var/scannable as num|null
	/// Description for scans
	var/scanner_desc as text|null

	/// Icon file to use for skybox
	var/skybox_icon //: /icon|null
	/// Icon state to use for skybox
	var/skybox_icon_state as text|null
	/// Shift from lower left corner of skybox
	var/skybox_pixel_x as num|null
	/// Shift from lower left corner of skybox
	var/skybox_pixel_y as num|null
	/// For showing to the pilot of the ship, so they see the 'real' appearance, despite others seeing the unknown ones
	var/image/real_appearance

	light_on = FALSE

	///~~If we need to render a map for cameras and helms for this object~~ basically can you look at and use this as a ship or station.
	var/render_map = FALSE as num

	// Stuff needed to render the map
	var/map_name as text|null
	var/atom/movable/screen/map_view/cam_screen
	/// All the plane masters that need to be applied.
	var/list/cam_plane_masters //: list(/atom/movable/screen)
	var/atom/movable/screen/background/cam_background

CAPABILITIES(/obj/effect/overmap)
	owns_one(nameof(cam_background), /atom/movable/screen/background, starts = when(nameof(render_map), /atom/movable/screen/background), starts_args = NO_LOC)
	owns_one(nameof(cam_screen), /atom/movable/screen/map_view, starts = when(nameof(render_map), /atom/movable/screen/map_view), starts_args = NO_LOC)
	owns_many(nameof(cam_plane_masters))
	keeps_if(PROC_REF(overmap_in_use))
	setup(PROC_REF(prepare_render_map))

/// Kept only when the map has an overmap (keeps_if()).
/obj/effect/overmap/proc/overmap_in_use() as num
	return using_map.use_overmap

/// Names the screen its map objects render to and sets them up.
/obj/effect/overmap/proc/prepare_render_map() as null
	if(render_map) // Initialize map objects
		map_name = "overmap_[REF(src)]_map"
		cam_screen.name = "screen"
		cam_screen.assigned_map = map_name
		cam_screen.del_on_map_removal = FALSE
		cam_screen.screen_loc = "[map_name]:1,1"

		for(var/atom/movable/screen/plane_master as anything in get_tgui_plane_masters())
			rel_add(src, nameof(cam_plane_masters), plane_master)

		for(var/atom/movable/screen/instance as anything in cam_plane_masters)
			instance.assigned_map = map_name
			instance.del_on_map_removal = FALSE
			instance.screen_loc = "[map_name]:CENTER"

		cam_background.assigned_map = map_name
		cam_background.del_on_map_removal = FALSE
		update_screen()


// Its real appearance holder is detached before phase 4 drops it (owns_one()).
/obj/effect/overmap/lifecycle_dematerialize()
	image_anchor(real_appearance, null)
	return ..()

/// The most skybox images kept at once (an approximate LRU: a world has a few dozen overmap objects).
#define OVERMAP_SKYBOX_CACHE_MAX 128

/// The skybox image of each overmap object (its icon at its own offset): built on first use, dropped when any object's representation expires.
DECLARE_SHARED_CACHE_EX(overmap_skybox_images, GLOBAL_PROC_REF(build_overmap_skybox_image), SC_EXPLICIT, OVERMAP_SKYBOX_CACHE_MAX, 0) //: list(text = /image)

/proc/build_overmap_skybox_image(obj/effect/overmap/object) as /image
	return object.build_skybox_representation()

//Overlay of how this object should look on other skyboxes
/obj/effect/overmap/proc/get_skybox_representation(zlevel as num) as /image
	return CACHED_KEY(overmap_skybox_images, SHARED_CACHE_UID(src), src)

/obj/effect/overmap/proc/build_skybox_representation() as /image
	if(!skybox_icon)
		return
	var/image/I = image(icon = skybox_icon, icon_state = skybox_icon_state)
	if(isnull(skybox_pixel_x))
		skybox_pixel_x = rand(200,600)
	if(isnull(skybox_pixel_y))
		skybox_pixel_y = rand(200,600)
	I.pixel_x = skybox_pixel_x
	I.pixel_y = skybox_pixel_y
	return I

/obj/effect/overmap/proc/expire_skybox_representation() as null
	INVALIDATE_SHARED_CACHE(overmap_skybox_images)

/obj/effect/overmap/proc/get_scan_data(mob/user) as text
	var/dat = {"\[b\]Scan conducted at\[/b\]: [stationtime2text()] [stationdate2text()]\n\n[scanner_desc]"}

	return dat

/obj/effect/overmap/Crossed(obj/effect/overmap/visitable/other)
	return

/obj/effect/overmap/Uncrossed(obj/effect/overmap/visitable/other)
	return

/**
 * Updates the screen object, which is displayed on all connected helms
 */
/obj/effect/overmap/proc/update_screen() as num
	if(render_map)
		var/list/visible_turfs /*: list(/turf) */ = list()
		for(var/turf/T in exterior_seen(4, get_turf(src)))
			visible_turfs += T

		var/list/bbox = get_bbox_of_atoms(visible_turfs)
		var/size_x = bbox[3] - bbox[1] + 1
		var/size_y = bbox[4] - bbox[2] + 1

		vis_set(cam_screen, visible_turfs)
		cam_background.icon_state = "clear"
		cam_background.fill_rect(1, 1, size_x, size_y)
		return TRUE
