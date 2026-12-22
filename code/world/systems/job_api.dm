/// Ordered job datums, detached from the system's mutable catalog list.
/datum/system/job/proc/occupation_snapshot() as /list /*returns: list(/datum/job)*/
	return occupations.Copy()

/// The respawn chooser retains its associative title-to-datum mapping.
/datum/system/job/proc/job_choices() as /list /*returns: list(text = /datum/job)*/
	return occupations_by_name.Copy()

/datum/system/job/proc/has_job_title(title as text) as num
	return title in occupations_by_name

/datum/system/job/proc/is_initialized() as num
	return initialized

/datum/system/job/proc/department_count() as num
	return length(department_datums)

/datum/system/job/proc/department_by_name(name as text) as /datum/department
	return LAZYACCESS(department_datums, name)

/datum/system/job/proc/department_name_at(index as num) as text
	return department_datums[index]

/datum/system/job/proc/record_shift_keys(title as text, list/keys /*: list(text) */) as null
	LAZYADDASSOC(shift_keys, title, keys)

/datum/system/job/proc/has_restricted_keys() as num
	return length(restricted_keys)

/datum/system/job/proc/is_restricted_key(title as text, key as text) as num
	var/list/keys = LAZYACCESS(restricted_keys, title)
	return key in keys
