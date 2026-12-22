SYSTEM_DEF(access)
	name = "Access"
	init_stage = INITSTAGE_MAIN

	VAR_PRIVATE/list/datum/access/priv_all_access_datums
	VAR_PRIVATE/list/datum/access/priv_all_access
	VAR_PRIVATE/list/datum/access/priv_station_access
	VAR_PRIVATE/list/datum/access/priv_centcom_access
	VAR_PRIVATE/list/datum/access/priv_syndicate_access
	VAR_PRIVATE/list/datum/access/priv_private_access

	VAR_PRIVATE/list/datum/access/priv_all_access_datums_id = list()
	VAR_PRIVATE/list/datum/access/priv_all_access_datums_region = list()
	VAR_PRIVATE/list/datum/access/priv_region_access = list()

/datum/system/access/initialize()
	priv_all_access_datums = init_subtypes(/datum/access)
	priv_all_access_datums = dd_sortedObjectList(priv_all_access_datums)

	for(var/datum/access/A in get_all_access_datums())
		priv_all_access_datums_id["[A.id]"] = A
		LAZYADD(priv_all_access_datums_region["[A.region]"], A)
		LAZYADD(priv_region_access["[A.region]"], A.id)

	priv_all_access = get_access_ids()
	priv_station_access = get_access_ids(ACCESS_TYPE_STATION)
	priv_centcom_access = get_access_ids(ACCESS_TYPE_CENTCOM)
	priv_syndicate_access = get_access_ids(ACCESS_TYPE_SYNDICATE)
	priv_private_access = get_access_ids(ACCESS_TYPE_PRIVATE)


/// CentCom job title -> its access list (shared; get_centcom_access() hands out copies).
GLOBAL_LIST_INIT(centcom_job_access, list( //: list(text = list(num))
	"VIP Guest" = list(ACCESS_CENT_GENERAL),
	"Custodian" = list(ACCESS_CENT_GENERAL, ACCESS_CENT_LIVING, ACCESS_CENT_STORAGE),
	"Thunderdome Overseer" = list(ACCESS_CENT_GENERAL, ACCESS_CENT_THUNDER),
	"Intel Officer" = list(ACCESS_CENT_GENERAL, ACCESS_CENT_LIVING),
	"Medical Officer" = list(ACCESS_CENT_GENERAL, ACCESS_CENT_LIVING, ACCESS_CENT_MEDICAL),
	"Death Commando" = list(ACCESS_CENT_GENERAL, ACCESS_CENT_SPECOPS, ACCESS_CENT_LIVING, ACCESS_CENT_STORAGE),
	"Research Officer" = list(ACCESS_CENT_GENERAL, ACCESS_CENT_SPECOPS, ACCESS_CENT_MEDICAL, ACCESS_CENT_TELEPORTER, ACCESS_CENT_STORAGE),
	"BlackOps Commander" = list(ACCESS_CENT_GENERAL, ACCESS_CENT_THUNDER, ACCESS_CENT_SPECOPS, ACCESS_CENT_LIVING, ACCESS_CENT_STORAGE, ACCESS_CENT_CREED),
))

/// A fresh copy of `job`'s CentCom access (callers assign it to a card, which edits it).
/datum/system/access/proc/get_centcom_access(job as text) as /list /*returns: list(/datum/access|num)*/
	if(job == "Supreme Commander")
		return get_all_centcom_access()
	var/list/access /*: list(num) */ = GLOB.centcom_job_access[job]
	return access?.Copy()

/datum/system/access/proc/get_all_access_datums() as /list /*returns: list(/datum/access)*/
	return priv_all_access_datums

/datum/system/access/proc/get_all_access_datums_by_id() as /list /*returns: list(/datum/access)*/
	return priv_all_access_datums_id

/datum/system/access/proc/get_all_access_datums_by_region() as /list /*returns: list(/datum/access)*/
	return priv_all_access_datums_region

/datum/system/access/proc/get_access_ids(access_types = ACCESS_TYPE_ALL as num) as /list /*returns: list(num)*/
	var/list/L /*: list(num) */ = list()
	for(var/datum/access/A in get_all_access_datums())
		if(A.access_type & access_types)
			L += A.id
	return L

/datum/system/access/proc/get_all_accesses() as /list /*returns: list(/datum/access)*/
	return priv_all_access

/datum/system/access/proc/get_all_station_access() as /list /*returns: list(/datum/access)*/
	return priv_station_access

/datum/system/access/proc/get_all_centcom_access() as /list /*returns: list(/datum/access)*/
	return priv_centcom_access

/datum/system/access/proc/get_all_syndicate_access() as /list /*returns: list(/datum/access)*/
	return priv_syndicate_access

/datum/system/access/proc/get_all_private_access() as /list /*returns: list(/datum/access)*/
	return priv_private_access

/datum/system/access/proc/get_region_accesses(code as num) /*returns: list(num)|/datum/access*/
	if(code == ACCESS_REGION_ALL)
		return get_all_station_access()

	return priv_region_access["[code]"]

/datum/system/access/proc/get_region_accesses_name(code as num) as text
	switch(code)
		if(ACCESS_REGION_ALL)
			return "All"
		if(ACCESS_REGION_SECURITY) //security
			return "Security"
		if(ACCESS_REGION_MEDBAY) //medbay
			return "Medbay"
		if(ACCESS_REGION_RESEARCH) //research
			return "Research"
		if(ACCESS_REGION_ENGINEERING) //engineering and maintenance
			return "Engineering"
		if(ACCESS_REGION_COMMAND) //command
			return "Command"
		if(ACCESS_REGION_GENERAL) //station general
			return "Station General"
		if(ACCESS_REGION_SUPPLY) //supply
			return "Supply"

/datum/system/access/proc/get_access_desc(id as num) as text
	var/list/access_list /*: list(/datum/access) */ = get_all_access_datums_by_id()
	var/datum/access/access_datum = access_list["[id]"]

	return access_datum ? access_datum.desc : ""

/datum/system/access/proc/get_centcom_access_desc(A as num) as text
	return get_access_desc(A)

/datum/system/access/proc/get_access_by_id(id as num|text) as /datum/access
	var/list/access_list /*: list(/datum/access) */ = get_all_access_datums_by_id()
	return access_list["[id]"]
