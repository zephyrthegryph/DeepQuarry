//
// Holo-Minimaps Generation Subsystem handles initialization of the holo minimaps.
// Look in code/modules/holomap/generate_holomap.dm to find generateHoloMinimaps()
//
SYSTEM_DEF(holomaps)
	name = "HoloMiniMaps"
	init_stage = INITSTAGE_MAIN
	needs = list(
		/datum/system/atoms
	)
	var/static/holomaps_initialized = FALSE as num
	var/static/list/holoMiniMaps = list() //: list(/icon)
	var/static/list/extraMiniMaps = list() //: list(text = /icon)


/datum/system/holomaps/initialize()
	generateHoloMinimaps()

/datum/system/holomaps/stat_entry(msg as text)
	if (!GLOB.Debug2)
		return // Only show up in stat panel if debugging is enabled.
	. = ..()

/datum/system/holomaps/proc/dump_nanomap_icons() as /list /*returns: list(text = text)*/
	. = list()

	// Only the levels rendered at init: z-levels added since (an expedition's preallocated
	// level) have no minimap.
	for(var/z = 1 to length(holoMiniMaps))
		var/icon/base = icon(HOLOMAP_ICON, "blank") // start at 480x480
		base.Scale(world.maxx, world.maxy) // scale down to perfectly fit the map size

		var/icon/walls = icon(holoMiniMaps[z])
		var/icon/areas = extraMiniMaps["[HOLOMAP_EXTRA_STATIONMAPAREAS]_[z]"]

		base.Blend(walls, ICON_OVERLAY)
		if(areas)
			base.Blend(areas, ICON_OVERLAY)

		var/fname = "[SPRITESHEET_DIR]minimap_[z].png"

		// Copy to a file
		fcopy(base, fname)

		// Strip DMI metadata to prevent any ~issues~
		var/error = rustg_dmi_strip_metadata(fname)
		if(length(error))
			stack_trace("Failed to strip [fname]: [error]")

		.["minimap_[z].png"] = fname
