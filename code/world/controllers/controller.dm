/datum/controller
	var/name as text|null

/datum/controller/proc/Initialize() as null

//cleanup actions
/datum/controller/proc/Shutdown() as null

//when we enter dmm_suite.load_map
/datum/controller/proc/StartLoadingMap() as null

//when we exit dmm_suite.load_map
/datum/controller/proc/StopLoadingMap() as null

/datum/controller/proc/Recover() as null

/datum/controller/proc/stat_entry(msg as text) as text
