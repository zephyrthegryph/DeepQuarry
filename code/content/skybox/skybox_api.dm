// The skybox system's API (code/modules/skybox_service.dm declares the system).
//
//   SSskybox.ready()                     the system, built on first use (it is lazy)
//   SSskybox.get_skybox(z)               the skybox overlay of a z-level
//   SSskybox.rebuild_skyboxes(zlevels)   drop the cached skyboxes of those z-levels (null: all) and refresh them

/// Typed, so `SSskybox.ready().var` reads as the system's own var.
/datum/system/skybox/ready()
	RETURN_TYPE(/datum/system/skybox)
	return ..()

/// The starlight config value (number/starlight), read from the config once and kept: every space turf asks at map load (space_appearance()).
/datum/system/skybox/proc/starlight_value() as num
	if(isnull(starlight))
		set_starlight(CONFIG_GET(number/starlight))
	return starlight

/// The starlight config value changed or the config reloaded: the next starlight_value() reads it again.
/datum/system/skybox/proc/starlight_forget() as null
	set_starlight(null)

SETTER(/datum/system/skybox, starlight)
/datum/system/skybox/proc/set_starlight(value as num) as num
	if(TRACKED_UNCHANGED(starlight, value))
		return FALSE
	starlight = value
	tracked_changed(src, nameof(starlight))
	return TRUE

/// A change to the starlight entry (load, an admin's Set or VV edit, a reset) drops the skybox system's copy.
/datum/config_entry/number/starlight/ValidateAndSet(str_val as text)
	. = ..()
	SSskybox?.starlight_forget()

/datum/config_entry/number/starlight/reset_to_default()
	..()
	SSskybox?.starlight_forget()

/// The map-edge appearance for an edge key (the static cache, read through the typed system).
/datum/system/skybox/proc/mapedge_appearance(key as text) as /mutable_appearance
	return mapedge_cache[key]

/// The dust appearance for a dust key.
/datum/system/skybox/proc/dust_appearance(key as text) as /mutable_appearance
	return dust_cache[key]

/// dust_cache as a flat list (see dust_by_index).
/datum/system/skybox/proc/dust_appearance_index() as /list /*returns: list(/mutable_appearance)*/
	return dust_by_index

/datum/system/skybox/proc/get_skybox(z as num) as /image
	if(!skybox_cache["[z]"])
		skybox_cache["[z]"] = generate_skybox(z)
	return skybox_cache["[z]"]

/datum/system/skybox/proc/rebuild_skyboxes(list/zlevels /*: list(num) */) as null
	for(var/z in zlevels)
		skybox_cache["[z]"] = generate_skybox(z)

	for(var/client/C in GLOB.clients)
		var/their_z = get_z(C.mob)
		if(!their_z) //Nullspace
			continue
		if(their_z in zlevels)
			C.update_skybox(1)
