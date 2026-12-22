GLOBAL_LIST_EMPTY(fake_sunlight_zs) //: list(num)

/obj/effect/fake_sun
	name = "fake sun"
	desc = "Deletes itself, but first updates all the lighting on outdoor turfs."
	icon = 'icons/effects/effects_vr.dmi'
	icon_state = "fakesun"
	invisibility = INVISIBILITY_ABSTRACT
	var/atom/movable/sun_visuals/sun
	var/atom/movable/weather_visuals/visuals
	var/family = null	/* Allows multipe maps that are THEORETICALLY connected to use the same settings when not in a connected Z stack */ //: text|null
	var/list/shared_settings /* Automatically set if using the family var */ //: record(brightness = num, color = text)
	var/list/choice //: record(brightness = num, color = text)

	var/do_sun = TRUE as num
	var/do_weather = FALSE as num
	var/advanced_lighting = FALSE as num


	var/weather_visuals_icon = 'icons/effects/weather.dmi'
	var/weather_visuals_icon_state = null as text|null

/// Every fake sun in the world, used for checking for family members: a registry, so a deleted sun leaves it.
REGISTRY_MEMBERSHIP(/obj/effect/fake_sun, REGISTRY_FAKE_SUNS)

CAPABILITIES(/obj/effect/fake_sun)
	after_init(0, then(PROC_REF(light_advanced)))
	after_init(0, then(PROC_REF(light_levels)))
	owns_one(nameof(sun), /atom/movable/sun_visuals)
	owns_one(nameof(visuals), /atom/movable/weather_visuals)

TYPE_TABLE_DECLARE(/obj/effect/fake_sun, fake_sun_light_setups, list( \
	list( \
	"brightness" = 1, \
	"color" = "#abfff7" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#F4EA55" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#EE9AC6" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#F07AD8" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#61AEF3" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#f3932d" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#631E8A" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#A3A291" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#F07AD8" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#61AEF3" \
	), \
	list( \
	"brightness" = 0.7, \
	"color" = "#f3932d" \
	), \
	list( \
	"brightness" = 0.5, \
	"color" = "#631E8A" \
	), \
	list( \
	"brightness" = 0.3, \
	"color" = "#253682" \
	), \
	list( \
	"brightness" = 0.1, \
	"color" = "#27024B" \
	), \
	list( \
	"brightness" = 0.1, \
	"color" = "#9AEAEE" \
	), \
	list( \
	"brightness" = 0.1, \
	"color" = "#B92B00" \
	), \
	list( \
	"brightness" = 0, \
	"color" = "#000000" \
	) \
))

/// The advanced-lighting sun: one planetary sunlight handler for the level, instead of coloured outdoor turfs.
/obj/effect/fake_sun/proc/light_advanced(datum/act/timer/A) as null
	if(!advanced_lighting)
		return
	do_sun = FALSE

	//Copied code
	if(family)	//Allows one to make multiple fake_suns to use the same settings
		for(var/obj/effect/fake_sun/l in REGISTRY_MEMBERS(REGISTRY_FAKE_SUNS))	//check all the suns that exist
			if(l.family == family && l.shared_settings)	//do you have settings we need?
				choice = l.shared_settings
				break
	if(!choice)	//We didn't get anything from our family, let's pick something
		var/list/sun_setup = pick(TYPE_TABLE_GET(src, fake_sun_light_setups))
		choice = sun_setup
		if(family)	//Let's pass our settings on to our family
			shared_settings = choice
	if(choice["brightness"] <= LIGHTING_SOFT_THRESHOLD) // dark!
		return
	//Copied code end

	var/datum/simple_sun/Ssun = new()
	Ssun.set_brightness(CLAMP01(choice["brightness"]))
	Ssun.color = text_or_null(choice["color"])
	var/datum/planet_sunlight_handler/pshandler = new(Ssun)
	SSlighting.register_sunlight_z(z, pshandler)
	SSlighting.update_sunlight(pshandler) //Queue an update for when it starts running

/// Lights the levels it is connected to, once they exist (a dark choice lights nothing).
/obj/effect/fake_sun/proc/light_levels(datum/act/timer/A) as null
	if(family)	//Allows one to make multiple fake_suns to use the same settings
		for(var/obj/effect/fake_sun/l in REGISTRY_MEMBERS(REGISTRY_FAKE_SUNS))	//check all the suns that exist
			if(l.family == family && l.shared_settings)	//do you have settings we need?
				choice = l.shared_settings
				break
	if(!choice)	//We didn't get anything from our family, let's pick something
		var/list/sun_setup = pick(TYPE_TABLE_GET(src, fake_sun_light_setups))
		choice = sun_setup
		if(family)	//Let's pass our settings on to our family
			shared_settings = choice
	if(choice["brightness"] <= LIGHTING_SOFT_THRESHOLD) // dark!
		return

	var/list/zees /*: list(num) */ = GetConnectedZlevels()
	var/min = z
	var/max = z
	for(var/zee in zees)
		if(zee < min)
			min = zee
		if(zee > max)
			max = zee

	var/list/all_turfs /*: list(/turf) */ = block(locate(1, 1, min), locate(world.maxx, world.maxy, max))
	var/list/turfs_to_use /*: list(/turf) */ = list()
	for(var/turf/T as anything in all_turfs)
		if(T.is_outdoors())
			turfs_to_use += T

	if(!turfs_to_use.len)
		WARNING("Fake sun placed on a level where it can't find any outdoor turfs to color at [x],[y],[z].")
		return

	rel_set(src, nameof(sun), new /atom/movable/sun_visuals(null))

	rel_set(src, nameof(visuals), new /atom/movable/weather_visuals(null))
	visuals.icon = weather_visuals_icon
	visuals.icon_state = weather_visuals_icon_state

	sun.set_color(choice["color"])
	sun.set_alpha(round(CLAMP01(choice["brightness"])*255,1))

	if(do_sun)
		LAZYOR(GLOB.fake_sunlight_zs, z)
		for(var/turf/T as anything in turfs_to_use)
			sun.apply_to_turf(T)

	if(do_weather)
		for(var/turf/T as anything in turfs_to_use)
			vis_add(T, visuals)

/obj/effect/fake_sun/warm
	name = "warm fake sun"
	desc = "Deletes itself, but first updates all the lighting on outdoor turfs to warm colors."

TYPE_TABLE(/obj/effect/fake_sun/warm, fake_sun_light_setups, list( \
	list( \
	"brightness" = 1, \
	"color" = "#E9FFB8" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#F4EA55" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#F07AD8" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#f3932d" \
	) \
))


/obj/effect/fake_sun/cool
	name = "fake sun"
	desc = "Deletes itself, but first updates all the lighting on outdoor turfs to cool colors."

TYPE_TABLE(/obj/effect/fake_sun/cool, fake_sun_light_setups, list( \
	list( \
	"brightness" = 1, \
	"color" = "#abfff7" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#2e30c9" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#61AEF3" \
	), \
	list( \
	"brightness" = 1, \
	"color" = "#61ddf3" \
	), \
	list( \
	"brightness" = 0.3, \
	"color" = "#253682" \
	), \
	list( \
	"brightness" = 0.1, \
	"color" = "#27024B" \
	) \
))

/obj/effect/fake_sun/underwater
	do_weather = TRUE
	weather_visuals_icon = 'icons/effects/weather.dmi'
	weather_visuals_icon_state = "underwater"

TYPE_TABLE(/obj/effect/fake_sun/underwater, fake_sun_light_setups, list( \
	list( \
	"brightness" = 1, \
	"color" = "#1c49ff" \
	) \
))
/obj/effect/fake_sun/underwater/lighter

TYPE_TABLE(/obj/effect/fake_sun/underwater/lighter, fake_sun_light_setups, list( \
	list( \
	"brightness" = 1, \
	"color" = "#4bd1f3" \
	) \
))

