#define SKYBOX_PADDING	4	// How much larger we want the skybox image to be than client's screen (in turfs)
#define SKYBOX_PIXELS	736	// Size of skybox image in pixels
#define SKYBOX_TURFS	(SKYBOX_PIXELS/WORLD_ICON_SIZE)

// Skybox screen object.
/atom/movable/screen/skybox
	name = "skybox"
	icon = null
	vis_flags = NONE
	appearance_flags = TILE_BOUND|PIXEL_SCALE
	mouse_opacity = 0
	anchored = TRUE
	screen_loc = "CENTER,CENTER"
	layer = BACKGROUND_LAYER
	plane = SKYBOX_PLANE
	blend_mode = BLEND_MULTIPLY // You actually need to do it this way or you see it in occlusion.
	/// The z-level's sky picture drawn on this screen.
	var/image/sky_image

/atom/movable/screen/skybox/draw(datum/look/look)
	..()
	look.overlay(sky_image)

// Adjust transform property to scale for client's view var. We assume the skybox is 736x736 px
/atom/movable/screen/skybox/proc/scale_to_view(view as num) as null
	var/matrix/M = matrix()
	// Translate to center the icon over us!
	M.Translate(-(SKYBOX_PIXELS - WORLD_ICON_SIZE) / 2)
	// Scale appropriately based on view size.  (7 results in scale of 1)
	view = text2num(view) || 7 // Sanitize
	M.Scale(((min(MAX_CLIENT_VIEW, view) + SKYBOX_PADDING) * 2 + 1) / SKYBOX_TURFS)
	src.transform = M

/client
	var/atom/movable/screen/skybox/skybox

/client/proc/update_skybox(rebuild as num) as null
	if(!skybox)
		rel_set(src, nameof(skybox), new /atom/movable/screen/skybox())
		skybox.scale_to_view(src.view)
		screen += skybox
		rebuild = 1

	var/turf/T = get_turf(eye)
	if(T)
		if(rebuild || !skybox.sky_image)
			var/image/deck_sky = SSskybox.ready().get_skybox(T.z)
			skybox.set_sky_image(deck_sky)
			// A screen has no turf, so a deferred draw queues behind the entire
			// map. Publish the cached deck picture before the first HUD snapshot.
			draw_now(skybox)
			screen |= skybox
		skybox.screen_loc = "CENTER:[(world.maxx>>1) - T.x],CENTER:[(world.maxy>>1) - T.y]"

/mob/Login()
	. = ..()
	client.update_skybox(TRUE)

/mob/onTransitZ(old_z as num, new_z as num)
	..()
	if(old_z != new_z)
		client?.update_skybox(TRUE)

/mob/Moved()
	. = ..()
	client?.update_skybox()

/mob/set_viewsize()
	. = ..()
	if (. && client)
		client.update_skybox()
		client.skybox?.scale_to_view(client.view)

#undef SKYBOX_PADDING
#undef SKYBOX_PIXELS
#undef SKYBOX_TURFS

