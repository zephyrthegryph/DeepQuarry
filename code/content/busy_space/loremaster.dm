//I AM THE LOREMASTER, ARE YOU THE GATEKEEPER?

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/lore/loremaster)
/datum/lore/loremaster
	var/list/organizations //: list(path = /datum/lore/organization)

CAPABILITIES(/datum/lore/loremaster)
	owns_many(nameof(organizations))

/datum/lore/loremaster/New()

	var/list/paths /*: list(path) */ = subtypesof(/datum/lore/organization)
	for(var/path in paths)
		// Some intermediate paths are not real organizations (ex. /datum/lore/organization/mil). Only do ones with names
		var/datum/lore/organization/instance = path
		if(initial(instance.name))
			instance = new path()
			rel_add(src, nameof(organizations), instance, path)
