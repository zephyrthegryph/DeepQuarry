/// Ordered job datums, detached from the system's mutable catalog list.
/datum/system/job/proc/occupation_snapshot()
	return occupations.Copy()

/// The respawn chooser retains its associative title-to-datum mapping.
/datum/system/job/proc/job_choices()
	return occupations_by_name.Copy()

/datum/system/job/proc/has_job_title(title)
	return title in occupations_by_name

/datum/system/job/proc/is_initialized()
	return initialized

/datum/system/job/proc/department_count() as num
	return length(department_datums)

/datum/system/job/proc/department_by_name(name)
	return LAZYACCESS(department_datums, name)

/datum/system/job/proc/department_name_at(index)
	return department_datums[index]

/datum/system/job/proc/record_shift_keys(title, list/keys)
	LAZYADDASSOC(shift_keys, title, keys)

/datum/system/job/proc/has_restricted_keys() as num
	return length(restricted_keys)

/datum/system/job/proc/is_restricted_key(title, key)
	var/list/keys = LAZYACCESS(restricted_keys, title)
	return key in keys
