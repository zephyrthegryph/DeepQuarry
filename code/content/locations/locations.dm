/datum/locations
	var/name as text|null
	var/desc as text|null
	var/list/children = list() /* ALLOW(instance_list): d: location tree children */ //: list(/datum/locations)
	var/parent //: /datum|null

/datum/locations/New(creator /*: /datum */)
	if(creator)
		parent = creator

//Galaxy

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/locations)
/datum/locations/milky_way
	name = "Milky Way Galaxy"
	desc = "The galaxy we all live in."

/datum/locations/milky_way/New()
	children.Add(
		new /datum/locations/sol(src),
		new /datum/locations/tau_ceti(src),
		new /datum/locations/nyx(src),
		new /datum/locations/qerrvallis(src),
		new /datum/locations/s_randarr(src),
		new /datum/locations/uueoa_esa(src),
		new /datum/locations/vir(src)
		)

