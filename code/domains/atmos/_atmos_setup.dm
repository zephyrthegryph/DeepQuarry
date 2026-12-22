//--------------------------------------------
// Pipe colors
//
// Add them here and to the GLOB.pipe_colors list
//  to automatically add them to all relevant
//  atmospherics devices.
//--------------------------------------------

/proc/pipe_color_check(color /*: text|list(num) */) as num
	if(!color)
		return 1
	for(var/C in GLOB.pipe_colors)
		if(color == GLOB.pipe_colors[C])
			return 1
	return 0

//--------------------------------------------
// Icon cache generation
//--------------------------------------------

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/pipe_icon_manager)
/datum/pipe_icon_manager
	var/pipe_icons[] //: list(text = /image)
	var/manifold_icons[] //: list(text = /image)
	var/device_icons[] //: list(text = /image)
	var/underlays[] //: list(text = /image)
	var/omni_icons[] //: list(text = /image)

/datum/pipe_icon_manager/New()
	check_icons()

/// A memoized pure function of its arguments: the icon tables are built once, on first use, from the icon files, and an entry never changes after.
/// A draw that reads an icon here has nothing to subscribe to (PROC_SUMMARY: no entity state is read).
PROC_SUMMARY(/datum/pipe_icon_manager/proc/get_atmos_icon)
/datum/pipe_icon_manager/proc/get_atmos_icon(device as text, dir as num|text, color as text, state as text) as /image
	check_icons()

	device = "[device]"
	state = "[state]"
	color = "[color]"
	dir = "[dir]"

	switch(device)
		if("pipe")
			return pipe_icons[state + color]
		if("manifold")
			return manifold_icons[state + color]
		if("device")
			return device_icons[state]
		if("omni")
			return omni_icons[state]
		if("underlay")
			return underlays[state + dir + color]

/datum/pipe_icon_manager/proc/check_icons() as null
	if(!pipe_icons)
		gen_pipe_icons()
	if(!manifold_icons)
		gen_manifold_icons()
	if(!device_icons)
		gen_device_icons()
	if(!omni_icons)
		gen_omni_icons()
	if(!underlays)
		gen_underlay_icons()

/datum/pipe_icon_manager/proc/gen_pipe_icons() as null
	if(!pipe_icons)
		pipe_icons = list()

	var/icon/pipe = new('icons/atmos/pipes.dmi')

	for(var/state in pipe.IconStates())
		if(!state || findtext(state, "map"))
			continue

		var/cache_name = state
		var/image/I = image('icons/atmos/pipes.dmi', icon_state = state)
		pipe_icons[cache_name] = I

		for(var/pipe_color in GLOB.pipe_colors)
			I = image('icons/atmos/pipes.dmi', icon_state = state)
			I.color = GLOB.pipe_colors[pipe_color]
			pipe_icons[state + "[GLOB.pipe_colors[pipe_color]]"] = I

	pipe = new ('icons/atmos/heat.dmi')
	for(var/state in pipe.IconStates())
		if(!state || findtext(state, "map"))
			continue
		pipe_icons["hepipe" + state] = image('icons/atmos/heat.dmi', icon_state = state)

	pipe = new ('icons/atmos/junction.dmi')
	for(var/state in pipe.IconStates())
		if(!state || findtext(state, "map"))
			continue
		pipe_icons["hejunction" + state] = image('icons/atmos/junction.dmi', icon_state = state)

/datum/pipe_icon_manager/proc/gen_manifold_icons() as null
	if(!manifold_icons)
		manifold_icons = list()

	var/icon/pipe = new('icons/atmos/manifold.dmi')

	for(var/state in pipe.IconStates())
		if(findtext(state, "clamps"))
			var/image/I = image('icons/atmos/manifold.dmi', icon_state = state)
			manifold_icons[state] = I
			continue

		if(findtext(state, "core") || findtext(state, "4way"))
			var/image/I = image('icons/atmos/manifold.dmi', icon_state = state)
			manifold_icons[state] = I
			for(var/pipe_color in GLOB.pipe_colors)
				I = image('icons/atmos/manifold.dmi', icon_state = state)
				I.color = GLOB.pipe_colors[pipe_color]
				manifold_icons[state + GLOB.pipe_colors[pipe_color]] = I

/datum/pipe_icon_manager/proc/gen_device_icons() as null
	if(!device_icons)
		device_icons = list()

	var/icon/device

	device = new('icons/atmos/vent_pump.dmi')
	for(var/state in device.IconStates())
		if(!state || findtext(state, "map"))
			continue
		device_icons["vent" + state] = image('icons/atmos/vent_pump.dmi', icon_state = "retro_" + state) // Retro vents

	device = new('icons/atmos/vent_scrubber.dmi')
	for(var/state in device.IconStates())
		if(!state || findtext(state, "map"))
			continue
		device_icons["scrubber" + state] = image('icons/atmos/vent_scrubber.dmi', icon_state = state)

/datum/pipe_icon_manager/proc/gen_omni_icons() as null
	if(!omni_icons)
		omni_icons = list()

	var/icon/omni = new('icons/atmos/omni_devices_vr.dmi') // New Icons

	for(var/state in omni.IconStates())
		if(!state || findtext(state, "map"))
			continue
		omni_icons[state] = image('icons/atmos/omni_devices_vr.dmi', icon_state = state) // New Icons

/datum/pipe_icon_manager/proc/gen_underlay_icons() as null

	if(!underlays)
		underlays = list()

	var/icon/pipe = new('icons/atmos/pipe_underlays.dmi')

	for(var/state in pipe.IconStates())
		if(state == "")
			continue

		var/cache_name = state

		for(var/D in GLOB.cardinal)
			var/image/I = image('icons/atmos/pipe_underlays.dmi', icon_state = state, dir = D)
			underlays[cache_name + "[D]"] = I
			for(var/pipe_color in GLOB.pipe_colors)
				I = image('icons/atmos/pipe_underlays.dmi', icon_state = state, dir = D)
				I.color = GLOB.pipe_colors[pipe_color]
				underlays[state + "[D]" + "[GLOB.pipe_colors[pipe_color]]"] = I

/*
	Leaving the old icon manager code commented out for now, as we may want to rewrite the new code to cleanly
	separate the newpipe icon caching (speshul supply and scrubber lines) from the rest of the pipe code.
*/

