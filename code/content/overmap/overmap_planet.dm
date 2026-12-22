/obj/effect/overmap/visitable/planet
	name = "planet"
	icon_state = "lush"
	in_space = 0

	unknown_name = "unknown planet"
	unknown_state = "planet"


	var/atmosphere_color = "FFFFFF" as text
	var/mountain_color = "#735555" as text
	var/surface_color = "#304A35" as text
	var/water_color = "#436499" as text
	var/has_rings = FALSE as num // set to true to get rings
	var/icecaps = null as text|null // Iconstate in icons/skybox/planet.dmi for the planet's icecaps
	var/ice_color = "E6F2F6" as text
	var/ring_color //: text|null
	var/skybox_offset_x = 0 as num
	var/skybox_offset_y = 0 as num

/obj/effect/overmap/visitable/planet/get_skybox_representation()
	var/image/skybox_image = image('icons/skybox/planet.dmi', "")

	var/list/layers /*: list(/image|null) */ = list(get_base_image())

	if(mountain_color)
		var/image/mountains = image('icons/skybox/planet.dmi', "mountains")
		mountains.color = mountain_color
		mountains.appearance_flags = PIXEL_SCALE
		layers += mountains

	if(water_color)
		var/image/water = image('icons/skybox/planet.dmi', "water")
		water.color = water_color
		water.appearance_flags = PIXEL_SCALE
		layers += water

	if(icecaps)
		var/image/ice = image('icons/skybox/planet.dmi', icecaps)
		ice.color = ice_color
		ice.appearance_flags = PIXEL_SCALE
		layers += ice

	var/image/shadow = image('icons/skybox/planet.dmi', "shadow")
	shadow.blend_mode = BLEND_MULTIPLY
	layers += shadow

	var/image/light = image('icons/skybox/planet.dmi', "lightrim")
	layers += light

	if(has_rings)
		var/image/rings = image('icons/skybox/planet_rings.dmi')
		rings.icon_state = pick("sparse", "dense")
		if(!ring_color)
			rings.color = pick("#f0fcff", "#dcc4ad", "#d1dcad", "#adb8dc")
		else
			rings.color = ring_color
		rings.pixel_x = -128
		rings.pixel_y = -128
		layers += rings

	look_composed_image(skybox_image, layers)
	skybox_image.pixel_x = rand(0,64)    + skybox_offset_x
	skybox_image.pixel_y = rand(128,256) + skybox_offset_y
	skybox_image.appearance_flags = RESET_COLOR
	return skybox_image

/obj/effect/overmap/visitable/planet/proc/get_base_image() as /image
	var/image/base = image('icons/skybox/planet.dmi', "base")
	base.color = get_surface_color()
	return base

/obj/effect/overmap/visitable/planet/proc/get_surface_color() as text
	return surface_color

/obj/effect/overmap/visitable/planet/proc/get_atmosphere_color() as text
	return atmosphere_color

