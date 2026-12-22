
//Exists to handle a few global variables that change enough to justify this. Technically a parallax, but it exhibits a skybox effect.
// The skybox system (was SSskybox): the space and dust appearances and the per-z skybox images. Data only; it builds
// its caches on first use (SSskybox.ready()). The API is in skybox_api.dm.
SYSTEM_DEF(skybox)
	name = "Space skybox"
	var/static/list/skybox_cache = list() /* ALLOW(cache): service-owned appearance tables with paired index lists */ //: list(text = /image|null)

	var/static/mutable_appearance/normal_space
	var/static/list/dust_cache = list() /* ALLOW(cache): service-owned appearance tables with paired index lists */ //: list(text = /mutable_appearance)
	/// dust_cache as a flat list: dust_by_index[n + 1] is dust_cache["[n]"]. Space turfs
	/// pick one each at map load, so the index skips building a string key per turf.
	var/static/list/dust_by_index = list() //: list(/mutable_appearance)
	var/static/list/speedspace_cache = list() /* ALLOW(cache): service-owned appearance tables */ //: list(text = /mutable_appearance)
	var/static/list/mapedge_cache = list() /* ALLOW(cache): service-owned appearance tables */ //: list(text = /mutable_appearance)
	var/static/list/phase_shift_by_x = list() //: list(num)
	var/static/list/phase_shift_by_y = list() //: list(num)
	/// The starlight config value (number/starlight), read once for every space turf a map load makes; null until read. Dropped when the config
	/// loads or the entry is set (starlight_forget()).
	var/starlight //: num|null

/datum/system/skybox/OnConfigLoad()
	starlight_forget()

/datum/system/skybox/boots_in_dag()
	return FALSE

/datum/system/skybox/initialize()
	if(initialized)
		return
	initialized = TRUE
	//Shuffle some lists
	phase_shift_by_x = get_cross_shift_list(15)
	phase_shift_by_y = get_cross_shift_list(15)

	//Create our 'normal' space appearance
	normal_space = new()
	normal_space.name = "\proper space"
	normal_space.desc = "Space!"
	normal_space.mouse_opacity = 2 //Always fully opaque. It's SPACE there can't be things BEHIND IT.
	normal_space.appearance_flags = TILE_BOUND|PIXEL_SCALE|KEEP_TOGETHER
	normal_space.plane = SPACE_PLANE
	normal_space.layer = TURF_LAYER
	normal_space.icon = 'icons/turf/space.dmi'
	normal_space.icon_state = "white"
	// Space is shown without dynamic lighting (luminosity 1, what turf_instance_setup() gives a turf outside it). Luminosity is part of the
	// appearance, so every space turf that takes one of these appearances in space_appearance() already has it; without it each of the ~184 k
	// space turfs at a minitest boot wrote luminosity back to 1 right after, one set_luminosity() call and one appearance change per turf.
	normal_space.luminosity = 1

	//Static
	for (var/i in 0 to 25)
		var/mutable_appearance/MA = new(normal_space)
		var/image/im = image('icons/turf/space_dust.dmi', "[i]")
		im.plane = DUST_PLANE
		im.alpha = 128 //80
		im.blend_mode = BLEND_ADD

		look_composed_image(MA, list(im))

		dust_cache["[i]"] = MA
		dust_by_index += MA

	//Moving
	for (var/i in 0 to 14)
		// NORTH/SOUTH
		var/mutable_appearance/MA = new(normal_space)
		var/image/im = image('icons/turf/space_dust_transit.dmi', "speedspace_ns_[i]")
		im.plane = DUST_PLANE
		im.blend_mode = BLEND_ADD
		look_composed_image(MA, list(im))
		speedspace_cache["NS_[i]"] = MA
		// EAST/WEST
		MA = new(normal_space)
		im = image('icons/turf/space_dust_transit.dmi', "speedspace_ew_[i]")
		im.plane = DUST_PLANE
		im.blend_mode = BLEND_ADD

		look_composed_image(MA, list(im))

		speedspace_cache["EW_[i]"] = MA

	//Over-the-edge images
	for (var/dir in ALL_POSSIBLE_DIRS)
		var/mutable_appearance/MA = new(normal_space)
		var/matrix/M = matrix()
		var/horizontal = (dir & (WEST|EAST))
		var/vertical = (dir & (NORTH|SOUTH))
		M.Scale(horizontal ? 8 : 1, vertical ? 8 : 1)
		MA.transform = M
		MA.appearance_flags = KEEP_APART | TILE_BOUND
		MA.plane = SPACE_PLANE
		MA.layer = 0

		if(dir & NORTH)
			MA.pixel_y = 112
		else if(dir & SOUTH)
			MA.pixel_y = -112

		if(dir & EAST)
			MA.pixel_x = 112
		else if(dir & WEST)
			MA.pixel_x = -112

		mapedge_cache["[dir]"] = MA

/datum/system/skybox/proc/generate_skybox(z as num) as /image
	var/datum/skybox_settings/settings = using_map.get_skybox_datum(z)

	var/list/new_overlays = list()

	var/image/res = image(settings.icon)
	res.appearance_flags = KEEP_TOGETHER

	var/image/base = image(settings.icon, settings.icon_state)
	base.color = settings.color

	if(settings.use_stars)
		var/image/stars = image(settings.icon, settings.star_state)
		stars.appearance_flags = RESET_COLOR
		look_composed_image(base, list(stars))

	new_overlays += base

	if(using_map.use_overmap && settings.use_overmap_details)
		var/obj/effect/overmap/visitable/O = get_overmap_sector(z)
		if(istype(O))
			var/image/self_image = O.generate_skybox(z)
			new_overlays += self_image
			if(isbelly(O.loc)) // Teehee
				base.icon = 'icons/skybox/skybox_vr.dmi'
				base.icon_state = "flesh"
			else
				for(var/obj/effect/overmap/visitable/other in O.loc)
					if(other != O)
						new_overlays += other.get_skybox_representation(z)

	// Allow events to apply custom overlays to skybox! (Awesome!)
	for(var/datum/event/E in SSevents.active_events())
		if(E.has_skybox_image && E.isRunning && (z in E.affecting_z))
			new_overlays += E.get_skybox_image()

	for(var/image/I in new_overlays)
		I.appearance_flags |= RESET_COLOR

	res.overlays = new_overlays

	return res

// Settings datum that maps can override to play with their skyboxes
/datum/skybox_settings
	var/icon = 'icons/skybox/skybox.dmi' //Path to our background. Lets us use anything we damn well please. Skyboxes need to be 736x736
	var/icon_state = "dyable" as text
	var/color as text|null
	var/random_color = FALSE as num

	var/use_stars = TRUE as num
	var/star_state = "stars" as text

	var/use_overmap_details = TRUE as num //Do we try to draw overmap visitables in our sector on the map?

/datum/skybox_settings/New()
	..()
	if(random_color)
		color = rgb(rand(0,255), rand(0,255), rand(0,255))
